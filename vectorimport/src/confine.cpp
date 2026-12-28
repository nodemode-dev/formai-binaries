#include "confine.h"

#include <cstdio>
#include <cstring>
#include <new>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#else
#include <csignal>
#include <ctime>
#include <iconv.h>
#include <sys/resource.h>
#include <sys/time.h>
#include <unistd.h>
#endif

#ifdef __APPLE__
#include <mach/mach.h>
extern "C" int sandbox_init(const char *profile, uint64_t flags, char **errorbuf);
extern "C" const char kSBXProfileNoNetwork[];
#endif

#ifdef __linux__
#include <cerrno>
#include <cstddef>
#include <fcntl.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#endif

namespace vectorimport
{

namespace
{

const char TIME_LINE[] = "{\"pages\":[],\"warnings\":[],\"error\":\"The file took longer to read than the time limit allows.\"}\n";
const char MEMORY_LINE[] = "{\"pages\":[],\"warnings\":[],\"error\":\"The file needs more memory than the limit allows.\"}\n";

void outOfMemory()
{
  leave(OVER_LIMIT, MEMORY_LINE);
}

}

#ifdef _WIN32

namespace
{

DWORD allowedMilliseconds = 0;

DWORD WINAPI watch(LPVOID)
{
  Sleep(allowedMilliseconds);
  leave(OVER_LIMIT, TIME_LINE);
}

}

void leave(int code, const char *line)
{
  static volatile LONG leaving = 0;
  if (InterlockedExchange(&leaving, 1))
    Sleep(INFINITE);
  DWORD count = 0;
  WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line, (DWORD)std::strlen(line), &count, nullptr);
  TerminateProcess(GetCurrentProcess(), (UINT)code);
  for (;;)
    Sleep(INFINITE);
}

void confine(const Limits &limits, const std::string &)
{
  std::set_new_handler(outOfMemory);
  SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
  if (HANDLE job = CreateJobObjectW(nullptr, nullptr))
  {
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION info;
    std::memset(&info, 0, sizeof(info));
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    info.BasicLimitInformation.ActiveProcessLimit = 1;
    info.ProcessMemoryLimit = (SIZE_T)(limits.memory << 20);
    if (!SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info, sizeof(info)) || !AssignProcessToJobObject(job, GetCurrentProcess()))
      fail(FILE_PROBLEM, "The memory limit could not be set.");
  }
  allowedMilliseconds = (DWORD)(limits.seconds * 1000);
  HANDLE thread = CreateThread(nullptr, 65536, watch, nullptr, 0, nullptr);
  if (!thread)
    fail(FILE_PROBLEM, "The time limit could not be set.");
  CloseHandle(thread);
}

#else

namespace
{

timespec deadline;
uint64_t memoryLimit = 0;

void tick(int)
{
  timespec now;
  clock_gettime(CLOCK_MONOTONIC, &now);
  if (now.tv_sec > deadline.tv_sec || (now.tv_sec == deadline.tv_sec && now.tv_nsec >= deadline.tv_nsec))
    leave(OVER_LIMIT, TIME_LINE);
#ifdef __APPLE__
  task_vm_info_data_t info;
  mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
  if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count) == KERN_SUCCESS && info.phys_footprint > memoryLimit)
    leave(OVER_LIMIT, MEMORY_LINE);
#endif
}

void limit(int what, rlim_t value)
{
  rlimit now;
  if (getrlimit(what, &now))
    return;
  if (now.rlim_max == RLIM_INFINITY || value < now.rlim_max)
    now.rlim_max = value;
  now.rlim_cur = now.rlim_max;
  setrlimit(what, &now);
}

void openConverters()
{
  static const char *const pages[] = {"CP932", "CP949", "CP936", "CP950", "CP1250", "CP1251", "CP1252", "CP1253", "CP1254", "CP1255", "CP1256", "CP1257", "CP1258", "CP874"};
  for (const char *page : pages)
    iconv_open("UTF-32LE", page);
}

#ifdef __linux__

void keepToOutput(const std::string &outputDirectory)
{
  const long abi = syscall(SYS_landlock_create_ruleset, nullptr, 0, LANDLOCK_CREATE_RULESET_VERSION);
  if (abi < 1)
    return;
  landlock_ruleset_attr rules;
  std::memset(&rules, 0, sizeof(rules));
  rules.handled_access_fs = (LANDLOCK_ACCESS_FS_MAKE_SYM << 1) - 1;
#ifdef LANDLOCK_ACCESS_FS_REFER
  if (abi >= 2)
    rules.handled_access_fs |= LANDLOCK_ACCESS_FS_REFER;
#endif
#ifdef LANDLOCK_ACCESS_FS_TRUNCATE
  if (abi >= 3)
    rules.handled_access_fs |= LANDLOCK_ACCESS_FS_TRUNCATE;
#endif
  const int ruleset = (int)syscall(SYS_landlock_create_ruleset, &rules, sizeof(rules.handled_access_fs), 0);
  if (ruleset < 0)
    return;
  landlock_path_beneath_attr beneath;
  std::memset(&beneath, 0, sizeof(beneath));
  beneath.allowed_access = LANDLOCK_ACCESS_FS_WRITE_FILE | LANDLOCK_ACCESS_FS_MAKE_REG | LANDLOCK_ACCESS_FS_REMOVE_FILE;
  beneath.parent_fd = open(outputDirectory.c_str(), O_PATH | O_DIRECTORY | O_CLOEXEC);
  if (beneath.parent_fd >= 0)
  {
    if (!syscall(SYS_landlock_add_rule, ruleset, LANDLOCK_RULE_PATH_BENEATH, &beneath, 0))
      syscall(SYS_landlock_restrict_self, ruleset, 0);
    close(beneath.parent_fd);
  }
  close(ruleset);
}

void keepToFewCalls()
{
#if defined(__x86_64__)
  const unsigned architecture = AUDIT_ARCH_X86_64;
#elif defined(__aarch64__)
  const unsigned architecture = AUDIT_ARCH_AARCH64;
#else
#error "no system call list for this processor"
#endif
#define ALLOW(name) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, (unsigned)SYS_##name, 0, 1), BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW)
  sock_filter program[] =
  {
    BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(seccomp_data, arch)),
    BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, architecture, 1, 0),
    BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS),
    BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(seccomp_data, nr)),
    ALLOW(brk),
    ALLOW(mmap),
    ALLOW(munmap),
    ALLOW(mremap),
    ALLOW(mprotect),
    ALLOW(madvise),
    ALLOW(futex),
    ALLOW(read),
    ALLOW(write),
    ALLOW(openat),
    ALLOW(close),
    ALLOW(unlinkat),
#ifdef SYS_unlink
    ALLOW(unlink),
#endif
#ifdef SYS_open
    ALLOW(open),
#endif
    ALLOW(fstat),
    ALLOW(newfstatat),
    ALLOW(lseek),
    ALLOW(clock_gettime),
    ALLOW(gettimeofday),
    ALLOW(getrandom),
    ALLOW(sched_yield),
    ALLOW(getpid),
    ALLOW(gettid),
    ALLOW(rt_sigaction),
    ALLOW(rt_sigprocmask),
    ALLOW(rt_sigreturn),
    ALLOW(restart_syscall),
    ALLOW(exit),
    ALLOW(exit_group),
    BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, (unsigned)SYS_tgkill, 0, 3),
    BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(seccomp_data, args[0])),
    BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, (unsigned)getpid(), 0, 1),
    BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
    BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | EPERM),
  };
#undef ALLOW
  sock_fprog filter;
  filter.len = (unsigned short)(sizeof(program) / sizeof(program[0]));
  filter.filter = program;
  prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &filter);
}

#endif

}

void leave(int code, const char *line)
{
  size_t left = std::strlen(line);
  while (left)
  {
    const ssize_t count = write(STDOUT_FILENO, line, left);
    if (count <= 0)
      break;
    line += count;
    left -= (size_t)count;
  }
  _exit(code);
}

void confine(const Limits &limits, const std::string &outputDirectory)
{
  std::set_new_handler(outOfMemory);
  openConverters();
  memoryLimit = limits.memory << 20;
  limit(RLIMIT_CORE, 0);
  limit(RLIMIT_CPU, (rlim_t)limits.seconds + 2);
  limit(RLIMIT_FSIZE, (rlim_t)(limits.output << 20) + (1 << 20));
#ifndef __APPLE__
  limit(RLIMIT_AS, (rlim_t)memoryLimit);
#endif

  clock_gettime(CLOCK_MONOTONIC, &deadline);
  deadline.tv_sec += (time_t)limits.seconds;
  struct sigaction action;
  std::memset(&action, 0, sizeof(action));
  sigfillset(&action.sa_mask);
  action.sa_flags = SA_RESTART;
  action.sa_handler = SIG_IGN;
  sigaction(SIGXFSZ, &action, nullptr);
  action.sa_handler = tick;
  sigaction(SIGALRM, &action, nullptr);
  itimerval timer;
  timer.it_interval.tv_sec = 0;
  timer.it_interval.tv_usec = 100000;
  timer.it_value = timer.it_interval;
  setitimer(ITIMER_REAL, &timer, nullptr);

#ifdef __APPLE__
  char *error = nullptr;
  sandbox_init(kSBXProfileNoNetwork, 1, &error);
#endif
#ifdef __linux__
  prctl(PR_SET_DUMPABLE, 0);
  if (!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0))
  {
    keepToOutput(outputDirectory);
    keepToFewCalls();
  }
#endif
  (void)outputDirectory;
}

#endif

void fail(int code, const char *message)
{
  std::string line("{\"pages\":[],\"warnings\":[],\"error\":\"");
  line += message;
  line += "\"}\n";
  leave(code, line.c_str());
}

}
