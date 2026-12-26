#ifndef VECTORIMPORT_CONFINE_H
#define VECTORIMPORT_CONFINE_H

#include <cstdint>
#include <string>

namespace vectorimport
{

struct Limits
{
  uint64_t pages = 200;
  uint64_t seconds = 60;
  uint64_t memory = 1024;
  uint64_t input = 256;
  uint64_t output = 256;
};

enum Exit
{
  DONE = 0,
  NOT_A_DRAWING = 2,
  UNSUPPORTED = 3,
  OVER_LIMIT = 4,
  FILE_PROBLEM = 5,
  USAGE = 64
};

[[noreturn]] void leave(int code, const char *line);
[[noreturn]] void fail(int code, const char *message);

void confine(const Limits &limits, const std::string &outputDirectory);

}

#endif
