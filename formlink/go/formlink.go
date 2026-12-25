// Package formlink lets the Form apps on one computer see each other and hand work over. SPEC.md is the contract; the
// Python package beside it reads and writes the same folders. Standard library only.
package formlink

import (
	"bytes"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"net"
	"net/url"
	"os"
	"path/filepath"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"sync"
	"time"
)

const (
	partAge   = 24 * time.Hour
	lease     = time.Hour
	parcelAge = 30 * 24 * time.Hour
	tempAge   = time.Hour
)

// Family is the folder the Form apps share. FORMAI_LINK_DIR overrides it.
func Family() (string, error) {
	if own := strings.TrimSpace(os.Getenv("FORMAI_LINK_DIR")); own != "" {
		if !filepath.IsAbs(own) {
			return "", refuse("FORMAI_LINK_DIR is not a full path")
		}
		return own, nil
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	switch runtime.GOOS {
	case "darwin":
		return filepath.Join(home, "Library", "Application Support", "formai"), nil
	case "windows":
		if base := os.Getenv("LOCALAPPDATA"); base != "" {
			return filepath.Join(base, "formai"), nil
		}
		return filepath.Join(home, "AppData", "Local", "formai"), nil
	}
	if base := os.Getenv("XDG_DATA_HOME"); filepath.IsAbs(base) {
		return filepath.Join(base, "formai"), nil
	}
	return filepath.Join(home, ".local", "share", "formai"), nil
}

func checkFolder(path string) error {
	info, err := os.Lstat(path)
	if err != nil {
		return err
	}
	if isLink(info) || !info.IsDir() {
		return fmt.Errorf("%w: %s is not a plain folder", ErrUnsafe, path)
	}
	if !mine(info) {
		return fmt.Errorf("%w: %s belongs to another user", ErrUnsafe, path)
	}
	if runtime.GOOS != "windows" && info.Mode().Perm()&0o077 != 0 {
		return os.Chmod(path, 0o700)
	}
	return nil
}

func folder(create bool, parts ...string) (string, error) {
	here, err := Family()
	if err != nil {
		return "", err
	}
	if create {
		if err := os.MkdirAll(here, 0o700); err != nil {
			return "", err
		}
	}
	info, err := os.Stat(here)
	if err != nil {
		return "", err
	}
	if openToAll(info) {
		return "", fmt.Errorf("%w: every user of this computer can write to %s", ErrUnsafe, here)
	}
	for _, part := range append([]string{"link"}, parts...) {
		here = filepath.Join(here, part)
		err := checkFolder(here)
		if errors.Is(err, fs.ErrNotExist) && create {
			if err := os.Mkdir(here, 0o700); err != nil && !errors.Is(err, fs.ErrExist) {
				return "", err
			}
			err = checkFolder(here)
		}
		if err != nil {
			return "", err
		}
	}
	return here, nil
}

func openPlain(path string) (*os.File, error) {
	info, err := os.Lstat(path)
	if err != nil {
		return nil, err
	}
	if isLink(info) {
		return nil, fmt.Errorf("%w: %s is a link", ErrUnsafe, filepath.Base(path))
	}
	file, err := os.OpenFile(path, os.O_RDONLY|noFollow, 0)
	if err != nil {
		if isLinkError(err) {
			return nil, fmt.Errorf("%w: %s is a link or not a plain file", ErrUnsafe, filepath.Base(path))
		}
		return nil, err
	}
	info, err = file.Stat()
	if err == nil && (!info.Mode().IsRegular() || !mine(info) || openToOthers(info)) {
		err = fmt.Errorf("%w: %s is not a private plain file", ErrUnsafe, filepath.Base(path))
	}
	if err != nil {
		file.Close()
		return nil, err
	}
	return file, nil
}

func readRecord(path string, limit int64, into any) error {
	file, err := openPlain(path)
	if err != nil {
		return err
	}
	defer file.Close()
	data, err := io.ReadAll(io.LimitReader(file, limit+1))
	if err != nil {
		return err
	}
	if int64(len(data)) > limit {
		return refuse("%s is too large", filepath.Base(path))
	}
	if err := json.Unmarshal(data, into); err != nil {
		return refuse("%s is not the JSON it should be", filepath.Base(path))
	}
	return nil
}

func token(bytes int) string {
	raw := make([]byte, bytes)
	if _, err := rand.Read(raw); err != nil {
		panic(err)
	}
	return hex.EncodeToString(raw)
}

func createFile(path string) (*os.File, error) {
	return os.OpenFile(path, os.O_WRONLY|os.O_CREATE|os.O_EXCL|noFollow, 0o600)
}

func encode(record any) []byte {
	var out bytes.Buffer
	enc := json.NewEncoder(&out)
	enc.SetEscapeHTML(false)
	enc.SetIndent("", "  ")
	if err := enc.Encode(record); err != nil {
		panic(err)
	}
	return out.Bytes()
}

func writeNew(path string, data []byte) error {
	file, err := createFile(path)
	if err != nil {
		return err
	}
	_, err = file.Write(data)
	if err == nil {
		err = file.Sync()
	}
	return errors.Join(err, file.Close())
}

func rename(source, target string) error {
	var err error
	for _, wait := range []int{20, 50, 100, 200, 400, 0} {
		if err = os.Rename(source, target); err == nil || !patientMove || !errors.Is(err, fs.ErrPermission) {
			return err
		}
		time.Sleep(time.Duration(wait) * time.Millisecond)
	}
	return err
}

func move(source, target string) (bool, error) {
	err := rename(source, target)
	if errors.Is(err, fs.ErrNotExist) {
		return false, nil
	}
	return err == nil, err
}

func writeWhole(path string, record any) error {
	temp := filepath.Join(filepath.Dir(path), fmt.Sprintf(".%s.%d.%s.tmp", filepath.Base(path), os.Getpid(), token(6)))
	err := writeNew(temp, encode(record))
	if err == nil {
		err = rename(temp, path)
	}
	if err != nil {
		os.Remove(temp)
	}
	return err
}

func readPresence(app string, running bool) (Presence, error) {
	var found Presence
	if err := checkApp(app); err != nil {
		return found, err
	}
	place := "known"
	if running {
		place = "apps"
	}
	here, err := folder(false, place)
	if err != nil {
		return found, err
	}
	if err := readRecord(filepath.Join(here, app+".json"), MaxRecord, &found); err != nil {
		return found, err
	}
	return found, found.check(app, running, false)
}

// Link is this app's place among the others, from Announce until Withdraw.
type Link struct {
	record Presence
	lock   sync.Mutex
	closed bool
}

// Announce says that this app runs, where, and what it takes. Withdraw must be called when the program ends.
func Announce(app, name, version, address string, accepts []Accept, does []string) (*Link, error) {
	record := Presence{Schema, app, name, version, address, os.Getpid(), accepts, does}
	if err := record.check(app, true, true); err != nil {
		return nil, err
	}
	link := &Link{record: record}
	if err := link.write(); err != nil {
		return nil, err
	}
	known, err := folder(true, "known")
	if err != nil {
		return nil, err
	}
	record.URL, record.PID = "", 0
	if err := writeWhole(filepath.Join(known, app+".json"), record); err != nil {
		return nil, err
	}
	return link, nil
}

func (l *Link) write() error {
	here, err := folder(true, "apps")
	if err != nil {
		return err
	}
	return writeWhole(filepath.Join(here, l.record.App+".json"), l.record)
}

// Withdraw takes this app's record away.
func (l *Link) Withdraw() {
	l.lock.Lock()
	defer l.lock.Unlock()
	if l.closed {
		return
	}
	l.closed = true
	if found, err := readPresence(l.record.App, true); err == nil && found.PID == os.Getpid() {
		if here, err := folder(false, "apps"); err == nil {
			os.Remove(filepath.Join(here, l.record.App+".json"))
		}
	}
}

func (l *Link) refresh() {
	l.lock.Lock()
	defer l.lock.Unlock()
	if l.closed {
		return
	}
	if found, err := readPresence(l.record.App, true); err != nil || !alive(found.PID) {
		l.write()
	}
}

func answers(address string) bool {
	u, err := url.Parse(address)
	if err != nil {
		return false
	}
	conn, err := net.DialTimeout("tcp", u.Host, 300*time.Millisecond)
	if err != nil {
		return false
	}
	conn.Close()
	return true
}

// App is another Form app: one that runs, or one FormPortal installed. Ready means it has said what it takes.
type App struct {
	App, Name, Version        string
	Accepts                   []Accept
	Does                      []string
	Running, Installed, Ready bool
	URL, Path                 string
	PID                       int
}

// Apps lists the running and the installed apps by name. With a kind, only those that take it.
func Apps(kind, format string) ([]App, error) {
	if kind != "" && Kinds[kind] == nil {
		return nil, refuse("not a kind: %.60q", kind)
	}
	all := map[string]*App{}
	here, err := folder(false, "apps")
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return nil, err
	}
	if err == nil {
		entries, err := os.ReadDir(here)
		if err != nil {
			return nil, err
		}
		for _, entry := range entries {
			name := entry.Name()
			if strings.HasPrefix(name, ".") && strings.HasSuffix(name, ".tmp") {
				if info, err := entry.Info(); err == nil && time.Since(info.ModTime()) > tempAge {
					os.Remove(filepath.Join(here, name))
				}
				continue
			}
			app, isRecord := strings.CutSuffix(name, ".json")
			if !isRecord {
				continue
			}
			found, err := readPresence(app, true)
			if err != nil {
				continue
			}
			if !alive(found.PID) {
				if again, err := readPresence(app, true); err == nil && again.PID == found.PID {
					os.Remove(filepath.Join(here, name))
				}
				continue
			}
			if found.PID == os.Getpid() || answers(found.URL) {
				all[app] = &App{App: app, Name: found.Name, Version: found.Version, Accepts: found.Accepts, Does: found.Does, Running: true, Ready: true, URL: found.URL, PID: found.PID}
			}
		}
	}
	for product, install := range Installs() {
		if product == "formportal" {
			continue
		}
		one := all[product]
		if one == nil {
			one = &App{App: product, Name: product, Version: install.Version}
			if known, err := readPresence(product, false); err == nil {
				one.Name, one.Accepts, one.Does, one.Ready = known.Name, known.Accepts, known.Does, true
			}
			all[product] = one
		}
		one.Installed, one.Path = true, install.Path
	}
	list := []App{}
	for _, one := range all {
		if kind == "" || takes(one.Accepts, kind, format) {
			list = append(list, *one)
		}
	}
	sort.Slice(list, func(i, j int) bool {
		a, b := strings.ToLower(list[i].Name), strings.ToLower(list[j].Name)
		return a < b || a == b && list[i].App < list[j].App
	})
	return list, nil
}

// File is one file to send.
type File struct {
	Name, Format string
	Data         io.Reader
}

// Send puts a parcel in the inbox of the app to and answers its id. Back names this app's own object when an answer is
// wanted, or the other app's object when this is the answer.
func (l *Link) Send(to, kind, title string, files []File, back *Back) (string, error) {
	me := l.record.App
	if err := checkApp(to); err != nil {
		return "", err
	}
	if to == me {
		return "", refuse("an app cannot send to itself")
	}
	now := time.Now().UTC()
	id := now.Format("20060102t150405") + "-" + token(16)
	parcel := Parcel{Schema, id, me, to, kind, title, nil, back, now.Format("2006-01-02T15:04:05Z")}
	for _, f := range files {
		parcel.Files = append(parcel.Files, FileEntry{Name: f.Name, Format: f.Format, SHA256: strings.Repeat("0", 64)})
	}
	if err := parcel.check(to, id); err != nil {
		return "", err
	}
	profile, err := readPresence(to, true)
	if err != nil {
		profile, err = readPresence(to, false)
	}
	if errors.Is(err, fs.ErrNotExist) {
		return "", fmt.Errorf("%w: %s has not run on this computer with this feature yet", ErrUnknownApp, to)
	} else if err != nil {
		return "", err
	}
	for _, f := range parcel.Files {
		if !parcel.Returned() && !profile.Takes(kind, f.Format) {
			return "", fmt.Errorf("%w: %s does not take %s as %s", ErrNotAccepted, profile.Name, f.Format, kind)
		}
	}
	here, err := folder(true, "inbox", to)
	if err != nil {
		return "", err
	}
	tidy(here)
	entries, err := os.ReadDir(here)
	if err != nil {
		return "", err
	}
	waiting := 0
	for _, entry := range entries {
		if idRule.MatchString(entry.Name()) {
			waiting++
		}
	}
	if waiting >= MaxWaiting {
		return "", ErrFull
	}
	part := filepath.Join(here, fmt.Sprintf("%s.%d.part", id, os.Getpid()))
	if err := os.Mkdir(part, 0o700); err != nil {
		return "", err
	}
	defer os.RemoveAll(part)
	room := MaxBytes
	for i, f := range files {
		size, sum, err := copyIn(filepath.Join(part, f.Name), f.Data, room)
		if err != nil {
			return "", err
		}
		room -= size
		parcel.Files[i].SHA256 = sum
	}
	if err := writeNew(filepath.Join(part, parcelFile), encode(parcel)); err != nil {
		return "", err
	}
	return id, rename(part, filepath.Join(here, id))
}

func copyIn(path string, data io.Reader, room int64) (int64, string, error) {
	if data == nil {
		return 0, "", refuse("a file needs its data")
	}
	file, err := createFile(path)
	if err != nil {
		return 0, "", err
	}
	digest := sha256.New()
	size, err := io.Copy(io.MultiWriter(file, digest), io.LimitReader(data, room+1))
	if err == nil && size > room {
		err = ErrTooLarge
	}
	if err == nil {
		err = file.Sync()
	}
	return size, hex.EncodeToString(digest.Sum(nil)), errors.Join(err, file.Close())
}

func tidy(here string) {
	entries, err := os.ReadDir(here)
	if err != nil {
		return
	}
	for _, entry := range entries {
		info, err := entry.Info()
		if err != nil || isLink(info) || !info.IsDir() {
			continue
		}
		name, path, age := entry.Name(), filepath.Join(here, entry.Name()), time.Since(info.ModTime())
		if m := partRule.FindStringSubmatch(name); m != nil {
			if pid, err := strconv.Atoi(m[2]); err != nil || !alive(pid) || age > partAge {
				os.RemoveAll(path)
			}
		} else if m := takenRule.FindStringSubmatch(name); m != nil {
			pid, err := strconv.Atoi(m[2])
			since, _ := strconv.ParseInt(m[3], 10, 64)
			held := time.Since(time.Unix(since, 0))
			if err != nil || !alive(pid) || held > lease || held < -time.Minute {
				move(path, filepath.Join(here, m[1]))
			}
		} else if goneRule.MatchString(name) {
			os.RemoveAll(path)
		} else if idRule.MatchString(name) && age > parcelAge {
			discard(path, name)
		}
	}
}

func discard(path, id string) (bool, error) {
	gone := filepath.Join(filepath.Dir(path), fmt.Sprintf("%s.%d.%s.gone", id, os.Getpid(), token(4)))
	moved, err := move(path, gone)
	if moved {
		os.RemoveAll(gone)
	}
	return moved, err
}

func load(path, app, id string) (Parcel, error) {
	var parcel Parcel
	info, err := os.Lstat(path)
	if err != nil {
		return parcel, err
	}
	if isLink(info) || !info.IsDir() {
		return parcel, fmt.Errorf("%w: a parcel is a plain folder", ErrUnsafe)
	}
	if err := readRecord(filepath.Join(path, parcelFile), MaxParcelRecord, &parcel); err != nil {
		return parcel, err
	}
	if err := parcel.check(app, id); err != nil {
		return parcel, err
	}
	total := int64(0)
	for i, f := range parcel.Files {
		info, err := os.Lstat(filepath.Join(path, f.Name))
		if err != nil {
			return parcel, err
		}
		if isLink(info) || !info.Mode().IsRegular() {
			return parcel, fmt.Errorf("%w: %s is not a plain file", ErrUnsafe, f.Name)
		}
		parcel.Files[i].Size = info.Size()
		total += info.Size()
	}
	if total > MaxBytes {
		return parcel, ErrTooLarge
	}
	return parcel, nil
}

// Inbox lists the parcels that wait for this app, oldest first. A folder that breaks a rule is left out.
func (l *Link) Inbox() ([]Parcel, error) {
	l.refresh()
	found := []Parcel{}
	here, err := folder(false, "inbox", l.record.App)
	if errors.Is(err, fs.ErrNotExist) {
		return found, nil
	} else if err != nil {
		return nil, err
	}
	tidy(here)
	entries, err := os.ReadDir(here)
	if err != nil {
		return nil, err
	}
	for _, entry := range entries {
		if idRule.MatchString(entry.Name()) {
			if parcel, err := load(filepath.Join(here, entry.Name()), l.record.App, entry.Name()); err == nil {
				found = append(found, parcel)
			}
		}
	}
	return found, nil
}

// Taken is a parcel this process holds. Drop it when it is open, release it when it could not be.
type Taken struct {
	Parcel
	Folder string
}

// Path is where a file of the parcel lies until Drop or Release.
func (t *Taken) Path(index int) string { return filepath.Join(t.Folder, t.Files[index].Name) }

// Drop deletes the parcel.
func (t *Taken) Drop() error {
	_, err := discard(t.Folder, t.ID)
	return err
}

// Release puts the parcel back in the inbox.
func (t *Taken) Release() error {
	_, err := move(t.Folder, filepath.Join(filepath.Dir(t.Folder), t.ID))
	return err
}

func verify(path, sum string) error {
	file, err := openPlain(path)
	if err != nil {
		return err
	}
	defer file.Close()
	digest := sha256.New()
	size, err := io.Copy(digest, io.LimitReader(file, MaxBytes+1))
	if err != nil {
		return err
	}
	if size > MaxBytes {
		return ErrTooLarge
	}
	if hex.EncodeToString(digest.Sum(nil)) != sum {
		return refuse("%s is not the file that was sent", filepath.Base(path))
	}
	return nil
}

// Take takes a parcel for this process alone and checks every file. Of two processes one gets it, the other ErrGone. A
// parcel whose files do not match is removed and the error is ErrDamaged.
func (l *Link) Take(id string) (*Taken, error) {
	if err := checkID(id); err != nil {
		return nil, err
	}
	here, err := folder(false, "inbox", l.record.App)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, ErrGone
	} else if err != nil {
		return nil, err
	}
	waiting := filepath.Join(here, id)
	if info, err := os.Lstat(waiting); errors.Is(err, fs.ErrNotExist) {
		return nil, ErrGone
	} else if err != nil {
		return nil, err
	} else if isLink(info) {
		return nil, fmt.Errorf("%w: a parcel is a plain folder", ErrUnsafe)
	}
	claim := filepath.Join(here, fmt.Sprintf("%s.%d.%d.taken", id, os.Getpid(), time.Now().Unix()))
	if moved, err := move(waiting, claim); err != nil {
		return nil, err
	} else if !moved {
		return nil, ErrGone
	}
	parcel, err := load(claim, l.record.App, id)
	for _, f := range parcel.Files {
		if err == nil {
			err = verify(filepath.Join(claim, f.Name), f.SHA256)
		}
	}
	switch {
	case err == nil:
		return &Taken{parcel, claim}, nil
	case errors.Is(err, ErrRefused), errors.Is(err, ErrUnsafe), errors.Is(err, ErrTooLarge), errors.Is(err, fs.ErrNotExist):
		discard(claim, id)
		return nil, fmt.Errorf("%w: %v", ErrDamaged, err)
	default:
		move(claim, waiting)
		return nil, err
	}
}

// Drop deletes a parcel that waits. False when there is none.
func (l *Link) Drop(id string) (bool, error) {
	if err := checkID(id); err != nil {
		return false, err
	}
	here, err := folder(false, "inbox", l.record.App)
	if errors.Is(err, fs.ErrNotExist) {
		return false, nil
	} else if err != nil {
		return false, err
	}
	waiting := filepath.Join(here, id)
	if info, err := os.Lstat(waiting); errors.Is(err, fs.ErrNotExist) {
		return false, nil
	} else if err != nil {
		return false, err
	} else if isLink(info) {
		return false, fmt.Errorf("%w: a parcel is a plain folder", ErrUnsafe)
	}
	return discard(waiting, id)
}
