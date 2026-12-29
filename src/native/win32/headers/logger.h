#pragma once
#include <cstdio>
#include <string>
#include <windows.h>

// Enable ANSI escape sequences for Windows console
inline void enableAnsiColors() {
  HANDLE hOut = GetStdHandle(STD_OUTPUT_HANDLE);
  DWORD dwMode = 0;
  GetConsoleMode(hOut, &dwMode);
  dwMode |= ENABLE_VIRTUAL_TERMINAL_PROCESSING;
  SetConsoleMode(hOut, dwMode);
}

// ANSI color codes matching cli-color
namespace AnsiColor {
  const char *const Reset = "\x1b[0m";
  // Exact matches for cli-color xterm codes
  const char *const Time = "\x1b[38;5;100m"; // clc.xterm(100) - timestamp (dark gold)
  const char *const Label = "\x1b[38;5;2m"; // clc.xterm(2) - label
  const char *const Message = "\x1b[38;5;7m"; // clc.xterm(7) - message
}

#define LOG(fmt, ...) do { \
    char buffer[1024]; \
    snprintf(buffer, sizeof(buffer), "%s[native] %s" fmt "%s\n", \
             AnsiColor::Label, AnsiColor::Message, ##__VA_ARGS__, AnsiColor::Reset); \
    enqueueLog(logTime() + buffer); \
} while(0)

inline std::string logTime() {
  SYSTEMTIME now;
  GetLocalTime(&now);
  char buffer[64];
  snprintf(buffer, sizeof(buffer), "%s[%02d:%02d:%02d.%03d] %s", AnsiColor::Time,
           now.wHour, now.wMinute, now.wSecond, now.wMilliseconds, AnsiColor::Reset);
  return buffer;
}

// Queues a UTF-8 text to be printed from a separate thread. Windows blocks any write to the console while
// its output is paused (text selection, Pause key). Never write from the main thread: it would stop
// handling http requests until somebody presses Enter in the terminal
void enqueueLog(std::string text);
