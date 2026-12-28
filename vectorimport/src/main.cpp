#include "confine.h"
#include "files.h"
#include "painter.h"

#include <libcdr/libcdr.h>
#include <librevenge-stream/librevenge-stream.h>

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shellapi.h>
#endif

using namespace vectorimport;

namespace
{

const char USAGE_TEXT[] =
  "usage: vectorimport [limits] IN OUTDIR\n"
  "Reads a .cdr or .cmx drawing and writes one SVG per page and pages.json into OUTDIR.\n"
  "  --max-pages N     pages read, then a warning (200)\n"
  "  --max-seconds N   longest time (60)\n"
  "  --max-memory MB   largest memory (1024)\n"
  "  --max-input MB    largest file read (256)\n"
  "  --max-output MB   largest SVG text in all (256)\n"
  "  --version         the versions of the program and its libraries\n"
  "exit: 0 done, 2 not such a file, 3 not supported, 4 over a limit, 5 a file could not be read or written, 64 usage\n";

std::string quoted(const std::string &text)
{
  std::string out("\"");
  for (const char c : text)
  {
    if (c == '"' || c == '\\')
    {
      out += '\\';
      out += c;
    }
    else if ((unsigned char)c < 0x20 || c == 0x7f)
    {
      char code[8];
      std::snprintf(code, sizeof(code), "\\u%04x", (unsigned char)c);
      out += code;
    }
    else
      out += c;
  }
  return out + "\"";
}

std::string number(double value)
{
  char text[64];
  std::snprintf(text, sizeof(text), "%.6f", value);
  return text;
}

std::string list(const std::vector<std::string> &items)
{
  std::string out("[");
  for (size_t i = 0; i < items.size(); ++i)
    out += (i ? "," : "") + quoted(items[i]);
  return out + "]";
}

struct Drawing
{
  const char *format = "";
  unsigned version = 0;
};

unsigned versionLetter(unsigned char c)
{
  if (c >= '1' && c <= '9')
    return c - '0';
  if (c >= 'A' && c <= 'Z')
    return c - 'A' + 10;
  return c == ' ' ? 3 : 0;
}

unsigned versionOf(librevenge::RVNGInputStream *input)
{
  if (!input)
    return 0;
  input->seek(0, librevenge::RVNG_SEEK_SET);
  unsigned long count = 0;
  const unsigned char *head = input->read(12, count);
  unsigned version = 0;
  if (head && count >= 2 && head[0] == 'W' && head[1] == 'L')
    version = count > 2 && head[2] == 'e' ? 1 : 2;
  else if (head && count == 12 && !std::memcmp(head, "RIFF", 4))
    version = versionLetter(head[11]);
  input->seek(0, librevenge::RVNG_SEEK_SET);
  return version;
}

bool looksRelated(const std::vector<unsigned char> &data, librevenge::RVNGInputStream &input)
{
  if (data.size() >= 12 && (!std::memcmp(&data[0], "RIFF", 4) || !std::memcmp(&data[0], "RIFX", 4)))
  {
    const char a = (char)(data[8] | 0x20), b = (char)(data[9] | 0x20);
    return a == 'c' && (b == 'd' || b == 'm');
  }
  return input.isStructured() && (input.existsSubStream("content/riffData.cdr") || input.existsSubStream("content/root.dat"));
}

[[noreturn]] void finish(const Painter &painter, const std::string &directory, const Drawing &drawing, const std::string &extra)
{
  const std::vector<std::string> svg = painter.svg();
  std::vector<std::string> warnings = painter.warnings();
  if (!extra.empty())
    warnings.push_back(extra);
  std::vector<std::string> written;
  std::string pages;
  const size_t count = svg.size() < painter.pages().size() ? svg.size() : painter.pages().size();
  for (size_t i = 0; i <= count; ++i)
  {
    std::string name, text;
    if (i < count)
    {
      name = "page-" + std::to_string(i + 1) + ".svg";
      const Page &page = painter.pages()[i];
      pages += std::string(i ? "," : "") + "{\"file\":" + quoted(name) + ",\"width\":" + number(page.width) + ",\"height\":" + number(page.height) + ",\"unit\":\"in\"}";
      text = svg[i];
    }
    else
    {
      name = "pages.json";
      text = "{\"pages\":[" + pages + "],\"warnings\":" + list(warnings) + ",\"fonts\":" + list(std::vector<std::string>(painter.fonts().begin(), painter.fonts().end())) + ",\"format\":" + quoted(drawing.format) + ",\"version\":" + std::to_string(drawing.version) + "}\n";
    }
    const std::string path = joinPath(directory, name);
    if (!writeNewFile(path, text))
    {
      for (const std::string &old : written)
        removeFile(old);
      fail(FILE_PROBLEM, "The pages could not be written to the output folder.");
    }
    written.push_back(path);
    if (i == count)
      leave(DONE, text.c_str());
  }
  std::abort();
}

int run(const std::vector<std::string> &args)
{
  Limits limits;
  std::vector<std::string> paths;
  for (size_t i = 0; i < args.size(); ++i)
  {
    if (args[i] == "--version")
    {
      std::printf("vectorimport %s\nlibcdr %s\nlibrevenge %s\nLittle CMS %s\nzlib %s\n", VECTORIMPORT_VERSION, LIBCDR_VERSION, LIBREVENGE_VERSION, LCMS2_VERSION, ZLIB_VERSION_BUILT);
      return DONE;
    }
    if (args[i] == "--help")
    {
      std::fputs(USAGE_TEXT, stdout);
      return DONE;
    }
    uint64_t *limit = args[i] == "--max-pages" ? &limits.pages : args[i] == "--max-seconds" ? &limits.seconds : args[i] == "--max-memory" ? &limits.memory
      : args[i] == "--max-input" ? &limits.input : args[i] == "--max-output" ? &limits.output : nullptr;
    if (limit)
    {
      const std::string value = i + 1 < args.size() ? args[++i] : "";
      if (value.empty() || value.size() > 5 || value.find_first_not_of("0123456789") != std::string::npos || !std::atoi(value.c_str()))
      {
        std::fputs(USAGE_TEXT, stderr);
        return USAGE;
      }
      *limit = (uint64_t)std::atoi(value.c_str());
    }
    else if (args[i].size() > 1 && args[i][0] == '-')
    {
      std::fputs(USAGE_TEXT, stderr);
      return USAGE;
    }
    else
      paths.push_back(args[i]);
  }
  if (paths.size() != 2 || paths[0].empty() || paths[1].empty())
  {
    std::fputs(USAGE_TEXT, stderr);
    return USAGE;
  }

  std::vector<unsigned char> data;
  switch (readFile(paths[0], limits.input << 20, data))
  {
  case ReadResult::OK:
    break;
  case ReadResult::MISSING:
    fail(FILE_PROBLEM, "There is no such file.");
  case ReadResult::NOT_A_FILE:
    fail(FILE_PROBLEM, "This is not a regular file.");
  case ReadResult::TOO_LARGE:
    fail(OVER_LIMIT, "The file is larger than the input limit allows.");
  case ReadResult::FAILED:
    fail(FILE_PROBLEM, "The file could not be read.");
  }
  if (!makeDirectory(paths[1]))
    fail(FILE_PROBLEM, "The output folder could not be made.");
  if (exists(joinPath(paths[1], "pages.json")) || exists(joinPath(paths[1], "page-1.svg")))
    fail(FILE_PROBLEM, "The output folder already holds pages; nothing is replaced.");

  confine(limits, paths[1]);

  if (data.size() < 12)
    fail(NOT_A_DRAWING, "This is not a .cdr or .cmx drawing.");
  librevenge::RVNGStringStream input(&data[0], (unsigned)data.size());

  Drawing drawing;
  bool cmx = false;
  if (libcdr::CDRDocument::isSupported(&input))
  {
    drawing.format = "cdr";
    drawing.version = versionOf(&input);
    if (!drawing.version && input.isStructured())
    {
      std::unique_ptr<librevenge::RVNGInputStream> inside(input.getSubStreamByName("content/riffData.cdr"));
      if (!inside)
        inside.reset(input.getSubStreamByName("content/root.dat"));
      drawing.version = versionOf(inside.get());
    }
  }
  else if (libcdr::CMXDocument::isSupported(&input))
  {
    drawing.format = "cmx";
    cmx = true;
  }
  else if (looksRelated(data, input))
    fail(UNSUPPORTED, "This version of the .cdr or .cmx format is not supported.");
  else
    fail(NOT_A_DRAWING, "This is not a .cdr or .cmx drawing.");

  Painter painter(limits.pages, limits.output << 20, [&] { finish(painter, paths[1], drawing, ""); });
  bool whole = false;
  try
  {
    whole = cmx ? libcdr::CMXDocument::parse(&input, &painter) : libcdr::CDRDocument::parse(&input, &painter);
  }
  catch (const std::bad_alloc &)
  {
    fail(OVER_LIMIT, "The file needs more memory than the limit allows.");
  }
  catch (...)
  {
  }
  painter.endPage();
  if (painter.pages().empty())
    fail(UNSUPPORTED, "No page of this drawing could be read: the file is damaged, or its version is not supported.");
  finish(painter, paths[1], drawing, whole ? "" : "The file is damaged or not fully understood; only a part of it was read.");
}

}

#ifdef _WIN32
int main()
{
  SetDllDirectoryW(L"");
  int count = 0;
  LPWSTR *wide = CommandLineToArgvW(GetCommandLineW(), &count);
  std::vector<std::string> args;
  for (int i = 1; i < count; ++i)
  {
    const int size = WideCharToMultiByte(CP_UTF8, 0, wide[i], -1, nullptr, 0, nullptr, nullptr);
    std::string text((size_t)(size > 0 ? size : 1), '\0');
    if (size > 0)
      WideCharToMultiByte(CP_UTF8, 0, wide[i], -1, &text[0], size, nullptr, nullptr);
    text.resize(text.size() - 1);
    args.push_back(text);
  }
  return run(args);
}
#else
int main(int argc, char **argv)
{
  return run(std::vector<std::string>(argv + 1, argv + argc));
}
#endif
