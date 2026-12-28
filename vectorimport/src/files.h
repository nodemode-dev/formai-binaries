#ifndef VECTORIMPORT_FILES_H
#define VECTORIMPORT_FILES_H

#include <cstdint>
#include <string>
#include <vector>

namespace vectorimport
{

enum class ReadResult { OK, MISSING, NOT_A_FILE, TOO_LARGE, FAILED };

ReadResult readFile(const std::string &path, uint64_t limit, std::vector<unsigned char> &data);
bool makeDirectory(const std::string &path);
bool exists(const std::string &path);
bool writeNewFile(const std::string &path, const std::string &data);
void removeFile(const std::string &path);
std::string joinPath(const std::string &directory, const std::string &name);

}

#endif
