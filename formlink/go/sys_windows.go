//go:build windows

package formlink

import (
	"errors"
	"io/fs"
	"syscall"
)

const (
	noFollow     = 0
	patientMove  = true
	queryLimited = 0x1000
	stillActive  = 259
)

func alive(pid int) bool {
	handle, err := syscall.OpenProcess(queryLimited, false, uint32(pid))
	if err != nil {
		return errors.Is(err, syscall.ERROR_ACCESS_DENIED)
	}
	defer syscall.CloseHandle(handle)
	var code uint32
	return syscall.GetExitCodeProcess(handle, &code) == nil && code == stillActive
}

func mine(fs.FileInfo) bool { return true }

func isLink(info fs.FileInfo) bool {
	if data, ok := info.Sys().(*syscall.Win32FileAttributeData); ok && data.FileAttributes&syscall.FILE_ATTRIBUTE_REPARSE_POINT != 0 {
		return true
	}
	return info.Mode()&(fs.ModeSymlink|fs.ModeIrregular) != 0
}

func openToOthers(fs.FileInfo) bool { return false }

func openToAll(fs.FileInfo) bool { return false }

func isLinkError(error) bool { return false }
