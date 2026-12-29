#include <condition_variable>
#include <deque>
#include <mutex>
#include <string>
#include <thread>
#include <windows.h>
#include "./headers/logger.h"

namespace {
  // Bounds memory while the console is paused
  constexpr size_t MAX_QUEUED_LOGS = 5000;

  struct LogQueue {
    std::mutex mutex;
    std::condition_variable ready;
    std::deque<std::string> items;
    size_t dropped = 0;
  };

  void writeToStdout(const std::string &text) {
    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD mode = 0;
    DWORD written = 0;
    if (!GetConsoleMode(out, &mode)) {
      // Redirected to a file or a pipe
      WriteFile(out, text.c_str(), static_cast<DWORD>(text.size()), &written, NULL);
      return;
    }
    int size = MultiByteToWideChar(CP_UTF8, 0, text.c_str(), static_cast<int>(text.size()), NULL, 0);
    std::wstring wide(size, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, text.c_str(), static_cast<int>(text.size()), &wide[0], size);
    WriteConsoleW(out, wide.c_str(), static_cast<DWORD>(wide.size()), &written, NULL);
  }

  void writeLoop(LogQueue *queue) {
    enableAnsiColors();
    while (true) {
      std::string text;
      {
        std::unique_lock<std::mutex> lock(queue->mutex);
        queue->ready.wait(lock, [queue] { return !queue->items.empty(); });
        if (queue->dropped) {
          text = "[native] Console was paused, skipped log entries: " + std::to_string(queue->dropped) + "\n";
          queue->dropped = 0;
        }
        text += queue->items.front();
        queue->items.pop_front();
      }
      writeToStdout(text);
    }
  }
}

void enqueueLog(std::string text) {
  // Never freed on purpose, the detached thread uses it until the process exits
  static LogQueue *queue = [] {
    auto *created = new LogQueue();
    std::thread(writeLoop, created).detach();
    return created;
  }();
  {
    std::lock_guard<std::mutex> lock(queue->mutex);
    if (queue->items.size() >= MAX_QUEUED_LOGS) {
      queue->items.pop_front();
      queue->dropped++;
    }
    queue->items.push_back(std::move(text));
  }
  queue->ready.notify_one();
}
