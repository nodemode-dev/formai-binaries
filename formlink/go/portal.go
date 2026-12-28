package formlink

import (
	"encoding/json"
	"os"
	"path/filepath"
	"runtime"
	"strings"
)

// Install is one app FormPortal installed on this computer.
type Install struct{ Path, Version, Channel string }

func portalRoot() string {
	if own := strings.TrimSpace(os.Getenv("FORMPORTAL_ROOT")); own != "" {
		return own
	}
	home, _ := os.UserHomeDir()
	switch runtime.GOOS {
	case "darwin":
		support := filepath.Join(home, "Library", "Application Support")
		now, old := filepath.Join(support, "studio.formai.portal"), filepath.Join(support, "dev.formai.portal")
		if _, err := os.Stat(now); err != nil {
			if info, err := os.Stat(old); err == nil && info.IsDir() {
				return old
			}
		}
		return now
	case "windows":
		base := os.Getenv("LOCALAPPDATA")
		if base == "" {
			base = filepath.Join(home, "AppData", "Local")
		}
		return filepath.Join(base, "FormPortal")
	}
	base := os.Getenv("XDG_DATA_HOME")
	if base == "" {
		base = filepath.Join(home, ".local", "share")
	}
	return filepath.Join(base, "formportal")
}

func readPlain(path string, into any) bool {
	info, err := os.Stat(path)
	if err != nil || info.Size() > 16<<20 {
		return false
	}
	data, err := os.ReadFile(path)
	return err == nil && json.Unmarshal(data, into) == nil
}

func inside(folder, path string) bool {
	a, err1 := filepath.EvalSymlinks(folder)
	b, err2 := filepath.EvalSymlinks(path)
	if err1 != nil || err2 != nil {
		return false
	}
	rel, err := filepath.Rel(a, b)
	return err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator))
}

// Installs reads FormPortal's records: per product, the first channel's install that exists in FormPortal's folder for it.
func Installs() map[string]Install {
	root, found := portalRoot(), map[string]Install{}
	var state struct {
		Installs []json.RawMessage `json:"installs"`
	}
	if !readPlain(filepath.Join(root, "installed.json"), &state) {
		return found
	}
	var raw map[string]json.RawMessage
	readPlain(filepath.Join(root, "preferences.json"), &raw)
	shared, own := "", map[string]any{}
	json.Unmarshal(raw["apps_folder"], &shared)
	json.Unmarshal(raw["app_folders"], &own)
	if strings.TrimSpace(shared) == "" {
		shared = filepath.Join(root, "apps")
	}
	for _, channel := range []string{"stable", "beta", "nightly"} {
		for _, item := range state.Installs {
			var row struct {
				Product, Channel string
				Current          struct{ Path, Version string }
			}
			if json.Unmarshal(item, &row) != nil || row.Channel != channel || row.Product == "" || row.Current.Path == "" {
				continue
			}
			if _, done := found[row.Product]; done {
				continue
			}
			base := shared
			if s, ok := own[row.Product].(string); ok && strings.TrimSpace(s) != "" {
				base = s
			}
			if inside(filepath.Join(base, row.Product), row.Current.Path) {
				found[row.Product] = Install{row.Current.Path, row.Current.Version, channel}
			}
		}
	}
	return found
}
