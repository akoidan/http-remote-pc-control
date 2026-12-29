#include <napi.h>
#include "./headers/keypress.h"
#include "./headers/window.h"
#include "./headers/mouse.h"
#include "./headers/monitor.h"
#include "./headers/process.h"
#include "./headers/logger.h"
#include "./headers/validators.h"
#include <windows.h>

void writeLog(const Napi::CallbackInfo &info) {
  GET_STRING_UTF8(info, 0, text);
  enqueueLog(text);
}

// Windows 11 may slow down processes whose window is in background, minimized or covered (EcoQoS).
// Controlling the policy with an empty state opts this process out of it
void disablePowerThrottling() {
  PROCESS_POWER_THROTTLING_STATE state{};
  state.Version = PROCESS_POWER_THROTTLING_CURRENT_VERSION;
  state.ControlMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
  state.StateMask = 0;
  if (SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &state, sizeof(state))) {
    LOG("Successfully disabled power throttling");
  } else {
    LOG("Failed to disable power throttling err=%lu", GetLastError());
  }
}

Napi::Object init(Napi::Env env, Napi::Object exports) {
  // Initialize window management
  windowInit(env, exports);

  // Initialize keyboard functions
  keyboardInit(env, exports);

  // Initialize mouse functions
  mouseInit(env, exports);

  // Initialize monitor functions
  monitorInit(env, exports);

  // Initialize process functions
  processInit(env, exports);

  disablePowerThrottling();

  exports.Set("writeLog", Napi::Function::New(env, writeLog));

  HANDLE hStdin = GetStdHandle(STD_INPUT_HANDLE);
  if (hStdin == INVALID_HANDLE_VALUE) {
    LOG("Failed to disable QuickEdit since GetStdHandle failed");
    return exports;
  }

  DWORD mode = 0;
  if (!GetConsoleMode(hStdin, &mode)) {
    LOG("Failed to disable QuickEdit since GetConsoleMode failed");
    return exports;
  }

  mode &= ~ENABLE_QUICK_EDIT_MODE;
  mode &= ~ENABLE_INSERT_MODE;
  mode |= ENABLE_EXTENDED_FLAGS;

  if (!SetConsoleMode(hStdin, mode)) {
    LOG("Failed to disable QuickEdit since SetConsoleMode failed");
    return exports;
  }
  LOG("Successfully disabled QuickEdit");
  return exports;
}

NODE_API_MODULE(NODE_GYP_MODULE_NAME, init)