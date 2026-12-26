#include "files.h"

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#else
#include <cerrno>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

namespace vectorimport
{

#ifdef _WIN32

namespace
{

std::wstring wide(const std::string &text)
{
  const int size = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, text.data(), (int)text.size(), nullptr, 0);
  std::wstring out((size_t)(size > 0 ? size : 0), L'\0');
  if (size > 0)
    MultiByteToWideChar(CP_UTF8, 0, text.data(), (int)text.size(), &out[0], size);
  return out;
}

}

ReadResult readFile(const std::string &path, uint64_t limit, std::vector<unsigned char> &data)
{
  HANDLE file = CreateFileW(wide(path).c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE)
  {
    const DWORD error = GetLastError();
    return error == ERROR_FILE_NOT_FOUND || error == ERROR_PATH_NOT_FOUND ? ReadResult::MISSING : ReadResult::FAILED;
  }
  LARGE_INTEGER size;
  ReadResult result = ReadResult::OK;
  if (GetFileType(file) != FILE_TYPE_DISK || !GetFileSizeEx(file, &size))
    result = ReadResult::NOT_A_FILE;
  else if ((uint64_t)size.QuadPart > limit)
    result = ReadResult::TOO_LARGE;
  else
  {
    data.resize((size_t)size.QuadPart);
    size_t done = 0;
    while (done < data.size())
    {
      DWORD count = 0;
      const DWORD want = (DWORD)(data.size() - done > (1u << 24) ? (1u << 24) : data.size() - done);
      if (!ReadFile(file, &data[done], want, &count, nullptr) || !count)
      {
        result = ReadResult::FAILED;
        break;
      }
      done += count;
    }
  }
  CloseHandle(file);
  return result;
}

bool makeDirectory(const std::string &path)
{
  if (CreateDirectoryW(wide(path).c_str(), nullptr))
    return true;
  const DWORD attributes = GetFileAttributesW(wide(path).c_str());
  return attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY);
}

bool exists(const std::string &path)
{
  return GetFileAttributesW(wide(path).c_str()) != INVALID_FILE_ATTRIBUTES;
}

bool writeNewFile(const std::string &path, const std::string &data)
{
  HANDLE file = CreateFileW(wide(path).c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
  if (file == INVALID_HANDLE_VALUE)
    return false;
  size_t done = 0;
  bool good = true;
  while (good && done < data.size())
  {
    DWORD count = 0;
    const DWORD want = (DWORD)(data.size() - done > (1u << 24) ? (1u << 24) : data.size() - done);
    good = WriteFile(file, data.data() + done, want, &count, nullptr) && count;
    done += count;
  }
  return CloseHandle(file) && good;
}

void removeFile(const std::string &path)
{
  DeleteFileW(wide(path).c_str());
}

std::string joinPath(const std::string &directory, const std::string &name)
{
  return directory + "\\" + name;
}

#else

ReadResult readFile(const std::string &path, uint64_t limit, std::vector<unsigned char> &data)
{
  const int file = open(path.c_str(), O_RDONLY | O_CLOEXEC | O_NONBLOCK);
  if (file < 0)
    return errno == ENOENT ? ReadResult::MISSING : ReadResult::FAILED;
  struct stat info;
  ReadResult result = ReadResult::OK;
  if (fstat(file, &info) || !S_ISREG(info.st_mode))
    result = ReadResult::NOT_A_FILE;
  else if ((uint64_t)info.st_size > limit)
    result = ReadResult::TOO_LARGE;
  else
  {
    data.resize((size_t)info.st_size);
    size_t done = 0;
    while (done < data.size())
    {
      const ssize_t count = read(file, &data[done], data.size() - done);
      if (count < 0 && errno == EINTR)
        continue;
      if (count <= 0)
      {
        result = ReadResult::FAILED;
        break;
      }
      done += (size_t)count;
    }
  }
  close(file);
  return result;
}

bool makeDirectory(const std::string &path)
{
  if (!mkdir(path.c_str(), 0755))
    return true;
  struct stat info;
  return !stat(path.c_str(), &info) && S_ISDIR(info.st_mode);
}

bool exists(const std::string &path)
{
  struct stat info;
  return !lstat(path.c_str(), &info);
}

bool writeNewFile(const std::string &path, const std::string &data)
{
  const int file = open(path.c_str(), O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0644);
  if (file < 0)
    return false;
  size_t done = 0;
  while (done < data.size())
  {
    const ssize_t count = write(file, data.data() + done, data.size() - done);
    if (count < 0 && errno == EINTR)
      continue;
    if (count <= 0)
    {
      close(file);
      return false;
    }
    done += (size_t)count;
  }
  return !close(file);
}

void removeFile(const std::string &path)
{
  unlink(path.c_str());
}

std::string joinPath(const std::string &directory, const std::string &name)
{
  return directory + "/" + name;
}

#endif

}
