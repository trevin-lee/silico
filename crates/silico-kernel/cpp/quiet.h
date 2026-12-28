// OCCT's messages kept off stdout: its STEP writer and reader say what they did through the
// default messenger, which prints it.
#pragma once

#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Message_Printer.hxx>

namespace silico_step {

// From here on OCCT prints no message.
inline void silence() {
  static const bool silenced = [] {
    Message::DefaultMessenger()->RemovePrinters(STANDARD_TYPE(Message_Printer));
    return true;
  }();
  (void)silenced;
}

} // namespace silico_step
