package formlink

import (
	"errors"
	"fmt"
	"net"
	"net/url"
	"regexp"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"
)

const (
	Version         = "0.1.0"
	Schema          = 1
	MaxBytes        = int64(2) << 30
	MaxFiles        = 256
	MaxRecord       = 64 << 10
	MaxParcelRecord = 1 << 20
	MaxWaiting      = 200
	parcelFile      = "parcel.json"
)

// Kinds are the kinds of work a parcel may hold, with the formats an app is expected to use for them.
var Kinds = map[string][]string{
	"vector":   {"svg", "fpth"},
	"picture":  {"png", "tiff", "psd"},
	"layout":   {"idml", "pdf"},
	"document": {"pdf", "docx", "md"},
	"audio":    {"wav", "flac", "mp3"},
	"video":    {"mp4", "mov", "webm"},
	"timeline": {"otio"},
}

var (
	ErrRefused     = errors.New("refused")
	ErrUnsafe      = errors.New("unsafe")
	ErrUnknownApp  = errors.New("unknown app")
	ErrNotAccepted = errors.New("not accepted")
	ErrTooLarge    = errors.New("a parcel holds at most 2 GB")
	ErrFull        = errors.New("too many parcels wait for that app")
	ErrGone        = errors.New("the parcel was already opened or removed")
	ErrDamaged     = errors.New("the parcel was damaged and has been removed")
)

var (
	appRule      = regexp.MustCompile(`^[a-z][a-z0-9]*(?:[.-][a-z0-9]+)*$`)
	idRule       = regexp.MustCompile(`^[0-9]{8}t[0-9]{6}-[0-9a-f]{32}$`)
	formatRule   = regexp.MustCompile(`^[a-z0-9]{1,16}$`)
	doesRule     = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{0,63}$`)
	shaRule      = regexp.MustCompile(`^[0-9a-f]{64}$`)
	madeRule     = regexp.MustCompile(`^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$`)
	reservedRule = regexp.MustCompile(`(?i)^(?:con|prn|aux|nul|com[0-9\x{b9}\x{b2}\x{b3}]|lpt[0-9\x{b9}\x{b2}\x{b3}])$`)
	partRule     = regexp.MustCompile(`^([0-9]{8}t[0-9]{6}-[0-9a-f]{32})\.([0-9]{1,10})\.part$`)
	takenRule    = regexp.MustCompile(`^([0-9]{8}t[0-9]{6}-[0-9a-f]{32})\.([0-9]{1,10})\.([0-9]{1,12})\.taken$`)
	goneRule     = regexp.MustCompile(`^[0-9]{8}t[0-9]{6}-[0-9a-f]{32}\.[0-9]{1,10}\.[0-9a-f]{8}\.gone$`)
)

func refuse(text string, args ...any) error {
	return fmt.Errorf("%w: %s", ErrRefused, fmt.Sprintf(text, args...))
}

type Accept struct {
	Kind    string   `json:"kind"`
	Formats []string `json:"formats"`
}

type Back struct {
	App      string `json:"app"`
	Document string `json:"document"`
	Object   string `json:"object"`
}

type FileEntry struct {
	Name   string `json:"name"`
	Format string `json:"format"`
	SHA256 string `json:"sha256"`
	Size   int64  `json:"-"`
}

type Parcel struct {
	Schema int         `json:"schema"`
	ID     string      `json:"id"`
	From   string      `json:"from"`
	To     string      `json:"to"`
	Kind   string      `json:"kind"`
	Title  string      `json:"title"`
	Files  []FileEntry `json:"files"`
	Back   *Back       `json:"back"`
	Made   string      `json:"made"`
}

// Returned is true when the parcel is an answer: Back names an object of the app that receives it.
func (p Parcel) Returned() bool { return p.Back != nil && p.Back.App == p.To }

// Presence is a running app's record. In the known folder it has no URL and no PID.
type Presence struct {
	Schema  int      `json:"schema"`
	App     string   `json:"app"`
	Name    string   `json:"name"`
	Version string   `json:"version"`
	URL     string   `json:"url,omitempty"`
	PID     int      `json:"pid,omitempty"`
	Accepts []Accept `json:"accepts"`
	Does    []string `json:"does"`
}

// Takes says whether the app takes the kind and, when format is not empty, the format.
func (p Presence) Takes(kind, format string) bool { return takes(p.Accepts, kind, format) }

func takes(accepts []Accept, kind, format string) bool {
	for _, a := range accepts {
		if a.Kind != kind {
			continue
		}
		if format == "" {
			return true
		}
		for _, f := range a.Formats {
			if f == format {
				return true
			}
		}
	}
	return false
}

func checkApp(value string) error {
	if len(value) > 32 || !appRule.MatchString(value) || reservedRule.MatchString(strings.SplitN(value, ".", 2)[0]) {
		return refuse("not an app id: %.60q", value)
	}
	return nil
}

func checkID(value string) error {
	if !idRule.MatchString(value) {
		return refuse("not a parcel id")
	}
	return nil
}

func checkLine(value, what string, limit int, empty bool) error {
	if !utf8.ValidString(value) || utf8.RuneCountInString(value) > limit || (!empty && strings.TrimSpace(value) == "") {
		return refuse("%s is missing or too long", what)
	}
	for _, c := range value {
		if unicode.IsControl(c) || c == 0x200e || c == 0x200f || c == 0x061c || (c >= 0x202a && c <= 0x202e) || (c >= 0x2066 && c <= 0x2069) {
			return refuse("%s holds a control character", what)
		}
	}
	return nil
}

func checkName(name string) error {
	if err := checkLine(name, "a file name", 200, false); err != nil {
		return err
	}
	if len(name) > 200 {
		return refuse("a file name is too long")
	}
	if strings.ContainsAny(name, `/\:*?"<>|`) || strings.Contains(name, "..") {
		return refuse("a file name holds a separator, two dots or a forbidden character: %q", name)
	}
	if strings.ContainsAny(name[:1], ". ") || strings.ContainsAny(name[len(name)-1:], ". ") {
		return refuse("a file name starts or ends with a dot or a space: %q", name)
	}
	if reservedRule.MatchString(strings.TrimRight(strings.SplitN(name, ".", 2)[0], " ")) || strings.ToLower(name) == parcelFile {
		return refuse("a reserved file name: %q", name)
	}
	return nil
}

func checkNames(files []FileEntry) error {
	seen := map[string]bool{}
	for _, f := range files {
		if err := checkName(f.Name); err != nil {
			return err
		}
		if !formatRule.MatchString(f.Format) {
			return refuse("not a format: %.60q", f.Format)
		}
		if seen[strings.ToLower(f.Name)] {
			return refuse("two files have the same name")
		}
		seen[strings.ToLower(f.Name)] = true
	}
	return nil
}

func checkBack(b *Back) error {
	if b == nil {
		return nil
	}
	if err := checkApp(b.App); err != nil {
		return err
	}
	if err := checkLine(b.Document, "back's document", 512, false); err != nil {
		return err
	}
	return checkLine(b.Object, "back's object", 512, true)
}

func loopback(value string) (string, error) {
	bad := refuse("not an address on this computer")
	u, err := url.Parse(value)
	if err != nil || u.Scheme != "http" || u.User != nil || (u.Path != "" && u.Path != "/") || u.RawQuery != "" || u.ForceQuery || u.Fragment != "" {
		return "", bad
	}
	port, err := strconv.Atoi(u.Port())
	if err != nil || port < 1 || port > 65535 {
		return "", bad
	}
	host := strings.ToLower(u.Hostname())
	if ip := net.ParseIP(host); host != "localhost" && (ip == nil || !ip.IsLoopback()) {
		return "", bad
	}
	return "http://" + net.JoinHostPort(host, strconv.Itoa(port)), nil
}

func (p *Presence) check(app string, running, strict bool) error {
	if p.Schema != Schema {
		return refuse("not a record this version reads")
	}
	if err := checkApp(p.App); err != nil {
		return err
	}
	if p.App != app {
		return refuse("the record names another app")
	}
	if err := checkLine(p.Name, "the name", 80, false); err != nil {
		return err
	}
	if err := checkLine(p.Version, "the version", 40, false); err != nil {
		return err
	}
	if len(p.Accepts) > 64 || len(p.Does) > 64 {
		return refuse("a list is too long")
	}
	accepts, does := []Accept{}, []string{}
	for _, a := range p.Accepts {
		good := Kinds[a.Kind] != nil && len(a.Formats) > 0 && len(a.Formats) <= 64
		for _, f := range a.Formats {
			good = good && formatRule.MatchString(f)
		}
		if good {
			accepts = append(accepts, a)
		} else if strict {
			return refuse("not a kind and its formats: %.60q", a.Kind)
		}
	}
	for _, d := range p.Does {
		if doesRule.MatchString(d) {
			does = append(does, d)
		} else if strict {
			return refuse("does holds something that is not a word like photo-edit")
		}
	}
	p.Accepts, p.Does = accepts, does
	if !running {
		p.URL, p.PID = "", 0
		return nil
	}
	if p.PID <= 0 {
		return refuse("the record has no pid")
	}
	clean, err := loopback(p.URL)
	p.URL = clean
	return err
}

func (p *Parcel) check(app, id string) error {
	if p.Schema != Schema {
		return refuse("not a record this version reads")
	}
	if checkID(p.ID) != nil || p.ID != id || p.To != app {
		return refuse("the parcel is not for this place")
	}
	if err := checkApp(p.From); err != nil {
		return err
	}
	if Kinds[p.Kind] == nil {
		return refuse("not a kind: %.60q", p.Kind)
	}
	if err := checkLine(p.Title, "the title", 200, true); err != nil {
		return err
	}
	if len(p.Files) < 1 || len(p.Files) > MaxFiles {
		return refuse("the parcel has no files, or too many")
	}
	if err := checkNames(p.Files); err != nil {
		return err
	}
	for _, f := range p.Files {
		if !shaRule.MatchString(f.SHA256) {
			return refuse("a file has no sha256")
		}
	}
	if !madeRule.MatchString(p.Made) {
		return refuse("the parcel has no date")
	}
	if err := checkBack(p.Back); err != nil {
		return err
	}
	if p.Back != nil && p.Back.App != p.From && p.Back.App != p.To {
		return refuse("back names a third app")
	}
	return nil
}
