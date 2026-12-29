// The C++ interface of rustscape, a simulator for physical systems.
//
// It needs C++17 and only this file, `rustscape.h` and the C library. Names and
// options are those of `docs/bindings.md`; `docs/bindings/cpp.md` introduces it.
//
// - Objects of the library release themselves. They can be moved but not
//   copied. An object that was moved away is refused when it is used.
// - Failures throw `rustscape::Error`. If a function of the program throws, the
//   caller of the run gets this exception itself.
// - Numbers without a unit are in SI units, and times are in seconds. An empty
//   unit stands for the SI unit.

#ifndef RUSTSCAPE_HPP
#define RUSTSCAPE_HPP

#include <array>
#include <complex>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <functional>
#include <iterator>
#include <limits>
#include <memory>
#include <optional>
#include <string>
#include <tuple>
#include <type_traits>
#include <utility>
#include <vector>

#include "rustscape.h"

namespace rustscape {

/// How serious a message is.
enum class Severity : std::int32_t {
  note = RUSTSCAPE_SEVERITY_NOTE,
  warning = RUSTSCAPE_SEVERITY_WARNING,
  error = RUSTSCAPE_SEVERITY_ERROR,
};

/// A place that a message is about.
struct Place {
  /// The file, or nothing for something that the compiler made.
  std::optional<std::string> file;
  /// Line and column from one, or 0.
  std::uint32_t line = 0;
  std::uint32_t column = 0;
  /// What is there.
  std::string text;
};

/// An error, a warning or a note.
struct Message {
  Severity severity = Severity::note;
  std::string code;
  std::string message;
  std::optional<std::string> help;
  /// The source line of the first place.
  std::optional<std::string> excerpt;
  /// Everything together, as the command line shows it.
  std::string text;
  std::vector<Place> places;
};

/// Why something failed. Copies share their content.
class Error : public std::exception {
 public:
  struct Content {
    std::string code;
    std::string message;
    std::string text;
    std::optional<std::string> file;
    std::uint32_t line = 0;
    std::uint32_t column = 0;
    std::optional<std::string> help;
    std::optional<double> time;
    std::vector<Message> messages;
  };

  explicit Error(Content content) : content_(std::make_shared<const Content>(std::move(content))) {}
  // Without moves, which would leave an error without a text.
  Error(const Error &) = default;
  Error &operator=(const Error &) = default;
  ~Error() override = default;

  /// All messages with their source lines, as the command line shows them.
  const char *what() const noexcept override { return content_->text.c_str(); }
  /// The kind of problem, such as `unit-mismatch`. Programs should look at this.
  const std::string &code() const noexcept { return content_->code; }
  /// What is wrong, in one sentence.
  const std::string &message() const noexcept { return content_->message; }
  /// Where the first problem is. Line and column count from one; 0 if unknown.
  const std::optional<std::string> &file() const noexcept { return content_->file; }
  std::uint32_t line() const noexcept { return content_->line; }
  std::uint32_t column() const noexcept { return content_->column; }
  /// Advice.
  const std::optional<std::string> &help() const noexcept { return content_->help; }
  /// The time in seconds, for errors in a run.
  const std::optional<double> &time() const noexcept { return content_->time; }
  /// Every message, and the warnings that came with them.
  const std::vector<Message> &messages() const noexcept { return content_->messages; }

 private:
  std::shared_ptr<const Content> content_;
};

/// A variable, input or parameter.
struct Channel {
  /// Its full name, such as `motor.i`.
  std::string name;
  /// The unit that it was declared with.
  std::string unit;
  /// The SI unit, in which all numbers without a unit are.
  std::string si_unit;
};

/// Numbers in memory that belongs to something else.
class Numbers {
 public:
  using value_type = double;
  using const_iterator = const double *;

  Numbers() = default;
  Numbers(const double *data, std::size_t size) noexcept : data_(data), size_(size) {}

  const double *data() const noexcept { return data_; }
  std::size_t size() const noexcept { return size_; }
  bool empty() const noexcept { return size_ == 0; }
  const double *begin() const noexcept { return data_; }
  const double *end() const noexcept { return size_ == 0 ? data_ : data_ + size_; }
  double operator[](std::size_t index) const noexcept { return data_[index]; }
  double front() const noexcept { return data_[0]; }
  double back() const noexcept { return data_[size_ - 1]; }

 private:
  const double *data_ = nullptr;
  std::size_t size_ = 0;
};

/// The rest of this namespace is for the classes below.
namespace detail {

/// Owns an object of the library.
template <typename T, rustscape_status (*Release)(T *)>
class Handle {
 public:
  Handle() = default;
  Handle(const Handle &) = delete;
  Handle &operator=(const Handle &) = delete;
  Handle(Handle &&other) noexcept : object_(std::exchange(other.object_, nullptr)) {}
  Handle &operator=(Handle &&other) noexcept {
    if (this != &other) {
      reset();
      object_ = std::exchange(other.object_, nullptr);
    }
    return *this;
  }
  ~Handle() { reset(); }

  T *get() const noexcept { return object_; }
  explicit operator bool() const noexcept { return object_ != nullptr; }
  /// Leaves the object to somebody else.
  T *detach() noexcept { return std::exchange(object_, nullptr); }
  /// Where the library puts a new object.
  T **out() noexcept {
    reset();
    return &object_;
  }

 private:
  void reset() noexcept {
    if (object_ != nullptr) {
      static_cast<void>(Release(std::exchange(object_, nullptr)));
    }
  }

  T *object_ = nullptr;
};

using ErrorHandle = Handle<rustscape_error, rustscape_error_release>;
using MessagesHandle = Handle<rustscape_messages, rustscape_messages_release>;
using NamesHandle = Handle<rustscape_names, rustscape_names_release>;
using ChannelsHandle = Handle<rustscape_channels, rustscape_channels_release>;
using SignaturesHandle = Handle<rustscape_signatures, rustscape_signatures_release>;
using ResultsHandle = Handle<rustscape_results, rustscape_results_release>;
using CancellerHandle = Handle<rustscape_canceller, rustscape_canceller_release>;
using WrittenHandle = Handle<rustscape_model_messages, rustscape_model_messages_release>;

inline std::optional<std::string> optional_text(const char *text) {
  return text == nullptr ? std::nullopt : std::optional<std::string>(text);
}

/// A struct that the library fills.
template <typename T>
T sized() noexcept {
  T record{};
  record.size = sizeof(T);
  return record;
}

inline Error simple_error(std::string code, std::string message) {
  Error::Content content;
  content.text = "error[" + code + "]: " + message;
  content.code = std::move(code);
  content.message = std::move(message);
  return Error(std::move(content));
}

/// For functions that fail only if the library is used in a wrong way.
inline void expect(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    throw simple_error(status == RUSTSCAPE_STATUS_INTERNAL ? "internal" : "invalid-argument",
                       rustscape_last_error_text());
  }
}

inline std::vector<Message> read(const MessagesHandle &handle) {
  std::size_t count = 0;
  expect(rustscape_messages_count(handle.get(), &count));
  std::vector<Message> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_message>();
    expect(rustscape_messages_get(handle.get(), index, &own));
    Message message;
    message.severity = static_cast<Severity>(own.severity);
    message.code = own.code;
    message.message = own.message;
    message.help = optional_text(own.help);
    message.excerpt = optional_text(own.excerpt);
    message.text = own.text;
    for (std::size_t position = 0; position < own.place_count; ++position) {
      auto place = sized<rustscape_place>();
      expect(rustscape_messages_place(handle.get(), index, position, &place));
      message.places.push_back({optional_text(place.file), place.line, place.column, place.text});
    }
    list.push_back(std::move(message));
  }
  return list;
}

/// What a function of the program returns after an exception.
constexpr std::int32_t thrown = -1381191752;

struct Failure {
  Error error;
  /// The exception of a function of the program.
  std::exception_ptr original;
};

inline Failure read(const ErrorHandle &handle) {
  auto info = sized<rustscape_error_info>();
  expect(rustscape_error_get(handle.get(), &info));
  MessagesHandle messages;
  expect(rustscape_error_messages(handle.get(), messages.out()));
  Error::Content content;
  content.code = info.code;
  content.message = info.message;
  content.text = info.text;
  content.file = optional_text(info.file);
  content.line = info.line;
  content.column = info.column;
  content.help = optional_text(info.help);
  // Only numbers that are not NaN equal themselves.
  if (info.time == info.time) {
    content.time = info.time;
  }
  content.messages = read(messages);
  std::exception_ptr original;
  if (info.has_original != 0 && info.original_status == thrown && info.original != nullptr) {
    original = *static_cast<const std::exception_ptr *>(info.original);
  }
  return {Error(std::move(content)), std::move(original)};
}

[[noreturn]] inline void raise() {
  std::exception_ptr original;
  {
    ErrorHandle handle;
    expect(rustscape_last_error(handle.out()));
    if (!handle) {
      throw simple_error("internal", "a function failed without an error");
    }
    Failure failure = read(handle);
    if (failure.original == nullptr) {
      throw failure.error;
    }
    original = std::move(failure.original);
  }
  std::rethrow_exception(std::move(original));
}

inline void check(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    raise();
  }
}

/// A text for the library, which would not see anything after a zero byte.
inline const char *text(const std::string &own) {
  if (own.find('\0') != std::string::npos) {
    throw simple_error("invalid-argument", "a text has a zero byte in it");
  }
  return own.c_str();
}

inline const char *text_or_null(const std::string &own) {
  return own.empty() ? nullptr : text(own);
}

/// A number for the library, where 0 stands for no choice. A 0 that the program
/// chose becomes a number that the library refuses, as in other languages.
inline double chosen(const std::optional<double> &own) noexcept {
  if (own && *own == 0.0) {
    return std::numeric_limits<double>::quiet_NaN();
  }
  return own.value_or(0.0);
}

/// Texts for the library. The strings must stay alive.
class Texts {
 public:
  explicit Texts(const std::vector<std::string> &own) {
    list_.reserve(own.size());
    for (const std::string &entry : own) {
      list_.push_back(text(entry));
    }
  }
  template <typename Pair, typename Pick>
  Texts(const std::vector<Pair> &own, Pick pick) {
    list_.reserve(own.size());
    for (const Pair &entry : own) {
      list_.push_back(text(pick(entry)));
    }
  }

  /// Never null, because null stands for a default.
  const char *const *data() const noexcept { return list_.empty() ? &nothing_ : list_.data(); }
  std::size_t size() const noexcept { return list_.size(); }

 private:
  std::vector<const char *> list_;
  const char *nothing_ = nullptr;
};

inline std::vector<std::string> read(const NamesHandle &handle) {
  std::size_t count = 0;
  expect(rustscape_names_count(handle.get(), &count));
  std::vector<std::string> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    const char *name = nullptr;
    expect(rustscape_names_get(handle.get(), index, &name));
    list.emplace_back(name);
  }
  return list;
}

inline std::vector<Channel> read(const ChannelsHandle &handle) {
  std::size_t count = 0;
  expect(rustscape_channels_count(handle.get(), &count));
  std::vector<Channel> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_channel>();
    expect(rustscape_channels_get(handle.get(), index, &own));
    list.push_back({own.name, own.unit, own.si_unit});
  }
  return list;
}

/// Asks an object for a list of variables, messages or names.
template <typename List, typename T>
auto ask(rustscape_status (*function)(const T *, List **), const T *object) {
  if constexpr (std::is_same_v<List, rustscape_channels>) {
    ChannelsHandle handle;
    check(function(object, handle.out()));
    return read(handle);
  } else if constexpr (std::is_same_v<List, rustscape_messages>) {
    MessagesHandle handle;
    check(function(object, handle.out()));
    return read(handle);
  } else {
    NamesHandle handle;
    check(function(object, handle.out()));
    return read(handle);
  }
}

/// Copies a list whose length is not known before.
template <typename Function>
std::vector<double> copy(Function function) {
  std::size_t count = 0;
  check(function(nullptr, 0, &count));
  std::vector<double> list(count);
  if (count > 0) {
    check(function(list.data(), list.size(), &count));
  }
  return list;
}

extern "C" {
inline void rustscape_hpp_release_exception(void *object) {
  delete static_cast<std::exception_ptr *>(object);
}
}

/// Hands the exception that is being handled over to the library.
inline std::int32_t pass_exception() noexcept {
  try {
    std::string message = "a function of the program threw an exception";
    try {
      throw;
    } catch (const std::exception &error) {
      message = error.what();
    } catch (...) {
    }
    const auto pass = [](const char *own) {
      auto *object = new std::exception_ptr(std::current_exception());
      return rustscape_callback_error(own, object, rustscape_hpp_release_exception);
    };
    // The text of an exception need not be UTF-8.
    if (pass(message.c_str()) != RUSTSCAPE_STATUS_OK) {
      static_cast<void>(pass(nullptr));
    }
    return thrown;
  } catch (...) {
    return 1;
  }
}

using TimeFunction = std::function<double(double)>;
using EquationFunction = std::function<double(Numbers)>;

struct TimeFunctions {
  TimeFunction value;
  TimeFunction rate;
};

extern "C" {
inline std::int32_t rustscape_hpp_value(void *user, double time, double *result) {
  try {
    *result = static_cast<const TimeFunctions *>(user)->value(time);
    return 0;
  } catch (...) {
    return pass_exception();
  }
}

inline std::int32_t rustscape_hpp_rate(void *user, double time, double *result) {
  try {
    *result = static_cast<const TimeFunctions *>(user)->rate(time);
    return 0;
  } catch (...) {
    return pass_exception();
  }
}

inline void rustscape_hpp_release_functions(void *user) {
  delete static_cast<TimeFunctions *>(user);
}

inline std::int32_t rustscape_hpp_equation(void *user, const double *arguments, std::size_t count,
                                           double *result) {
  try {
    *result = (*static_cast<const EquationFunction *>(user))(Numbers(arguments, count));
    return 0;
  } catch (...) {
    return pass_exception();
  }
}

inline void rustscape_hpp_release_equation(void *user) {
  delete static_cast<EquationFunction *>(user);
}
}

}  // namespace detail

/// The last error of this thread, if there was one. After an exception of a
/// function of the program, this tells the time that the function was asked for.
inline std::optional<Error> last_error() {
  detail::ErrorHandle handle;
  detail::expect(rustscape_last_error(handle.out()));
  return handle ? std::optional<Error>(detail::read(handle).error) : std::nullopt;
}

/// Forgets the last error of this thread, with the exception that belongs to it.
inline void clear_last_error() noexcept { rustscape_clear_last_error(); }

/// The version of the library that is loaded, such as `1.2.0`.
inline std::string version() { return rustscape_version(); }

/// How many objects of the library exist.
inline std::size_t object_count() {
  std::size_t count = 0;
  detail::check(rustscape_object_count(&count));
  return count;
}

/// Reads a time such as `2 ms` in seconds.
inline double seconds(const std::string &text) {
  double value = 0.0;
  detail::check(rustscape_seconds(detail::text(text), &value));
  return value;
}

/// Reads a frequency such as `50 Hz` or `0.4 kHz` in hertz.
inline double hertz(const std::string &text) {
  double value = 0.0;
  detail::check(rustscape_hertz(detail::text(text), &value));
  return value;
}

/// A frequency from a number in hertz, as in `options.phasor = 50.0`, or from a
/// text with a unit, as in `options.phasor = "50 Hz"`.
class Frequency {
 public:
  Frequency(double value) : hertz_(value) {}
  Frequency(const std::string &text) : hertz_(rustscape::hertz(text)) {}
  Frequency(const char *text) : Frequency(std::string(text)) {}

  double hertz() const noexcept { return hertz_; }

 private:
  double hertz_;
};

/// How to compile a model.
struct CompileOptions {
  /// Parameters that can change without compiling again.
  std::vector<std::string> adjustable;
  /// Inputs whose rate of change matters, with `zero`, `supplied`, or the time
  /// constant of a filter such as `10 ms`.
  std::vector<std::pair<std::string, std::string>> input_derivatives;
  /// Computes the amplitudes of what alternates with this frequency.
  std::optional<Frequency> phasor = std::nullopt;
  /// With `phasor`: angles that turn with the network.
  std::vector<std::string> rotating = {};
};

/// How to run a model and what to record.
struct Options {
  double stop = 10.0;
  double rtol = 1e-6;
  double atol = 1e-9;
  /// `bdf`, `bdf1` to `bdf5`, `trapezoidal` or `backward-euler`.
  std::string method = "bdf";
  /// A fiftieth of `stop` if it is not given.
  std::optional<double> max_step;
  /// Patterns of variables to record and not to record.
  std::vector<std::string> record = {"**"};
  std::vector<std::string> without;
  /// Record at multiples of this time instead of after each step.
  std::optional<double> interval;
  bool events = false;
  bool conserve_impulses = false;
  bool energy = false;
  /// Bytes that recorded values may use before older ones move to a file.
  std::optional<std::uint64_t> memory_limit;
  /// How many threads compute the steps of a large network, or the pieces of one
  /// that is split; 0 stands for one on each processor. The results are the same.
  std::uint32_t threads = 1;
};

namespace detail {

/// Options for the library. The original must stay alive.
class RunChoices {
 public:
  explicit RunChoices(const Options &options)
      : record_(options.record), without_(options.without) {
    check(rustscape_options_init(&own_, sizeof own_));
    own_.stop = options.stop;
    own_.rtol = options.rtol;
    own_.atol = options.atol;
    own_.method = text(options.method);
    own_.max_step = chosen(options.max_step);
    own_.record = record_.data();
    own_.record_count = record_.size();
    own_.without = without_.data();
    own_.without_count = without_.size();
    own_.interval = chosen(options.interval);
    own_.events = options.events ? 1 : 0;
    own_.conserve_impulses = options.conserve_impulses ? 1 : 0;
    own_.energy = options.energy ? 1 : 0;
    own_.threads = options.threads == 0 ? -1 : static_cast<std::int64_t>(options.threads);
    // No memory at all is as little as one byte.
    if (options.memory_limit) {
      own_.memory_limit = *options.memory_limit == 0 ? 1 : *options.memory_limit;
    }
  }
  RunChoices(const RunChoices &) = delete;
  RunChoices &operator=(const RunChoices &) = delete;

  const rustscape_options *get() const noexcept { return &own_; }

 private:
  Texts record_;
  Texts without_;
  rustscape_options own_{};
};

using Pair = std::pair<std::string, std::string>;

/// Names with values for the library. The original must stay alive.
class Pairs {
 public:
  explicit Pairs(const std::vector<Pair> &own)
      : names_(own, [](const Pair &pair) -> const std::string & { return pair.first; }),
        values_(own, [](const Pair &pair) -> const std::string & { return pair.second; }) {}

  const char *const *names() const noexcept { return names_.data(); }
  const char *const *values() const noexcept { return values_.data(); }
  std::size_t size() const noexcept { return names_.size(); }

 private:
  Texts names_;
  Texts values_;
};

/// Options for compiling. The original must stay alive.
class CompileChoices {
 public:
  explicit CompileChoices(const CompileOptions &options)
      : adjustable_(options.adjustable),
        derivatives_(options.input_derivatives),
        rotating_(options.rotating) {
    check(rustscape_compile_options_init(&own_, sizeof own_));
    own_.adjustable = adjustable_.data();
    own_.adjustable_count = adjustable_.size();
    own_.input_derivative_names = derivatives_.names();
    own_.input_derivative_values = derivatives_.values();
    own_.input_derivative_count = derivatives_.size();
    if (options.phasor) {
      own_.phasor = chosen(options.phasor->hertz());
    }
    own_.rotating = rotating_.data();
    own_.rotating_count = rotating_.size();
  }
  CompileChoices(const CompileChoices &) = delete;
  CompileChoices &operator=(const CompileChoices &) = delete;

  const rustscape_compile_options *get() const noexcept { return &own_; }

 private:
  Texts adjustable_;
  Pairs derivatives_;
  Texts rotating_;
  rustscape_compile_options own_{};
};

}  // namespace detail

/// A list of numbers that belongs to results and keeps them alive.
class Column : public Numbers {
 public:
  /// Name and units. The numbers are in the SI unit.
  const std::string &name() const noexcept { return channel_.name; }
  const std::string &unit() const noexcept { return channel_.unit; }
  const std::string &si_unit() const noexcept { return channel_.si_unit; }

 private:
  friend class Results;
  Column(std::shared_ptr<const detail::ResultsHandle> owner, Channel channel, const double *data,
         std::size_t size)
      : Numbers(data, size), owner_(std::move(owner)), channel_(std::move(channel)) {}

  std::shared_ptr<const detail::ResultsHandle> owner_;
  Channel channel_;
};

/// Units in files.
enum class Units : std::int32_t {
  declared = RUSTSCAPE_UNITS_DECLARED,
  si = RUSTSCAPE_UNITS_SI,
};

/// A change of the mode of a chart.
struct ModeChange {
  double time = 0.0;
  std::string chart;
  /// The mode that was left, or nothing at the start.
  std::optional<std::string> from;
  std::string to;
};

/// The recorded values of a run. They never change.
///
///     for (const rustscape::Column &column : results) {
///       for (double value : column) { ... }
///     }
class Results {
 public:
  explicit Results(detail::ResultsHandle handle)
      : handle_(std::make_shared<const detail::ResultsHandle>(std::move(handle))),
        columns_(detail::ask(rustscape_results_columns, native())) {}
  Results(const Results &) = delete;
  Results &operator=(const Results &) = delete;
  Results(Results &&) noexcept = default;
  Results &operator=(Results &&) noexcept = default;
  ~Results() = default;

  /// Goes through the columns.
  class Iterator {
   public:
    using iterator_category = std::input_iterator_tag;
    using value_type = Column;
    using difference_type = std::ptrdiff_t;
    using pointer = void;
    using reference = Column;

    Iterator(const Results *results, std::size_t index) : results_(results), index_(index) {}
    Column operator*() const { return results_->column_at(index_); }
    Iterator &operator++() {
      ++index_;
      return *this;
    }
    Iterator operator++(int) {
      Iterator old = *this;
      ++index_;
      return old;
    }
    bool operator==(const Iterator &other) const noexcept { return index_ == other.index_; }
    bool operator!=(const Iterator &other) const noexcept { return index_ != other.index_; }

   private:
    const Results *results_;
    std::size_t index_;
  };

  Iterator begin() const { return Iterator(this, 0); }
  Iterator end() const { return Iterator(this, columns_.size()); }

  /// The name of the model.
  std::string model() const {
    const char *name = nullptr;
    detail::check(rustscape_results_model(native(), &name));
    return name;
  }

  /// The number of recorded moments, which is the length of every column.
  std::size_t size() const {
    std::size_t count = 0;
    detail::check(rustscape_results_count(native(), &count));
    return count;
  }

  /// The recorded variables in the order of the columns.
  const std::vector<Channel> &columns() const noexcept { return columns_; }

  /// The recorded times in seconds, without a copy.
  Column times() const {
    const double *data = nullptr;
    std::size_t count = 0;
    detail::check(rustscape_results_times(native(), &data, &count));
    return Column(handle_, {"time", "s", "s"}, data, count);
  }

  /// The values of a variable in SI units, without a copy.
  Column column(const std::string &name) const {
    const double *data = nullptr;
    std::size_t count = 0;
    detail::check(rustscape_results_column(native(), detail::text(name), &data, &count));
    Channel channel{name, {}, {}};
    for (const Channel &own : columns_) {
      if (own.name == name) {
        channel = own;
      }
    }
    return Column(handle_, std::move(channel), data, count);
  }

  /// The values of the column with an index.
  Column column_at(std::size_t index) const {
    const double *data = nullptr;
    std::size_t count = 0;
    detail::check(rustscape_results_column_at(native(), index, &data, &count));
    return Column(handle_, columns_[index], data, count);
  }

  /// A copy of the values of a variable in a unit.
  std::vector<double> values(const std::string &name, const std::string &unit = {}) const {
    const char *own = detail::text(name);
    const char *wanted = detail::text_or_null(unit);
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_results_values(native(), own, wanted, list, capacity, count);
    });
  }

  /// The nominal frequency in hertz, if the model was compiled with `phasor`.
  std::optional<double> phasor_frequency() const {
    double value = 0.0;
    detail::check(rustscape_results_phasor_frequency(native(), &value));
    return value == 0.0 ? std::nullopt : std::optional(value);
  }

  /// The peak amplitude of a variable that alternates, at each recorded time.
  std::vector<double> amplitude(const std::string &name, const std::string &unit = {}) const {
    const char *own = detail::text(name);
    const char *wanted = detail::text_or_null(unit);
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_results_amplitude(native(), own, wanted, list, capacity, count);
    });
  }

  /// The phase of a variable that alternates in radians: zero for
  /// `sin(2*pi*f*time)`, and positive for what is ahead of it.
  std::vector<double> phase(const std::string &name) const {
    const char *own = detail::text(name);
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_results_phase(native(), own, list, capacity, count);
    });
  }

  /// A variable of the model without phasors at some times in seconds.
  std::vector<double> waveform(const std::string &name, const std::vector<double> &times,
                               const std::string &unit = {}) const {
    std::vector<double> values(times.size());
    detail::check(rustscape_results_waveform(native(), detail::text(name),
                                             detail::text_or_null(unit), times.data(),
                                             times.size(), values.data()));
    return values;
  }

  /// The names of the modes that the values of a chart stand for: 0 is the first
  /// of them. Nothing for other variables.
  std::optional<std::vector<std::string>> modes(const std::string &name) const {
    detail::NamesHandle names;
    detail::check(rustscape_results_modes(native(), detail::text(name), names.out()));
    return names ? std::optional(detail::read(names)) : std::nullopt;
  }

  /// Every change of a mode, beginning with those at the start.
  std::vector<ModeChange> mode_changes() const {
    std::size_t count = 0;
    detail::check(rustscape_results_mode_change_count(native(), &count));
    std::vector<ModeChange> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_mode_change>();
      detail::check(rustscape_results_mode_change(native(), index, &own));
      list.push_back({own.time, own.chart, detail::optional_text(own.from), own.to});
    }
    return list;
  }

  /// The rows just before and just after each event.
  std::vector<std::pair<std::size_t, std::size_t>> events() const {
    std::size_t count = 0;
    detail::check(rustscape_results_event_count(native(), &count));
    std::vector<std::pair<std::size_t, std::size_t>> list(count);
    for (std::size_t index = 0; index < count; ++index) {
      detail::check(
          rustscape_results_event(native(), index, &list[index].first, &list[index].second));
    }
    return list;
  }

  /// Writes a file. Its ending chooses the format: `.csv`, `.parquet` or
  /// `.arrow`. The path is UTF-8.
  void save(const std::string &path, Units units = Units::declared) const {
    detail::check(
        rustscape_results_save(native(), detail::text(path), static_cast<std::int32_t>(units)));
  }

  /// The object of the C interface.
  const rustscape_results *native() const noexcept { return handle_ ? handle_->get() : nullptr; }

 private:
  // Columns share it, so that they stay valid.
  std::shared_ptr<const detail::ResultsHandle> handle_;
  std::vector<Channel> columns_;
};

/// A function of time that supplies an input. It is called at the start and then
/// at multiples of an interval, or whenever the solver needs it.
///
/// It must depend on nothing but the time, and several threads can call it at
/// the same time during a sweep.
class InputFunction {
 public:
  explicit InputFunction(std::function<double(double)> value) : value_(std::move(value)) {}

  /// The time between samples. Without it, it is a hundredth of `stop`.
  InputFunction &every(double interval) {
    every_ = interval;
    return *this;
  }
  /// Declares that the function is smooth, so that the solver can ask any time.
  InputFunction &continuous(bool choice = true) {
    continuous_ = choice;
    return *this;
  }
  /// The rate of change for each second.
  InputFunction &rate(std::function<double(double)> function) {
    rate_ = std::move(function);
    return *this;
  }
  /// The unit of the results.
  InputFunction &unit(std::string name) {
    unit_ = std::move(name);
    return *this;
  }

 private:
  friend class Simulation;
  friend class MixedSimulation;

  /// Hands the function over with a function of the library.
  template <typename Call>
  void give(Call call) {
    if (!value_) {
      throw detail::simple_error("invalid-argument", "the function is empty");
    }
    rustscape_input_function own{};
    detail::check(rustscape_input_function_init(&own, sizeof own));
    own.value = detail::rustscape_hpp_value;
    own.rate = rate_ ? detail::rustscape_hpp_rate : nullptr;
    own.every = detail::chosen(every_);
    own.continuous = continuous_ ? 1 : 0;
    own.unit = detail::text_or_null(unit_);
    own.release = detail::rustscape_hpp_release_functions;
    // From here on it belongs to the library, even if the call fails.
    own.user = new detail::TimeFunctions{std::move(value_), std::move(rate_)};
    detail::check(call(&own));
  }

  std::function<double(double)> value_;
  std::function<double(double)> rate_;
  std::optional<double> every_;
  bool continuous_ = false;
  std::string unit_;
};

/// Whether a run went as far as it should.
enum class Progress : std::int32_t {
  reached = RUSTSCAPE_PROGRESS_REACHED,
  cancelled = RUSTSCAPE_PROGRESS_CANCELLED,
  paused = RUSTSCAPE_PROGRESS_PAUSED,
  finished = RUSTSCAPE_PROGRESS_FINISHED,
};

/// How serious something is that a model wrote.
enum class Level : std::int32_t {
  output = RUSTSCAPE_LEVEL_OUTPUT,
  info = RUSTSCAPE_LEVEL_INFO,
  warning = RUSTSCAPE_LEVEL_WARNING,
  error = RUSTSCAPE_LEVEL_ERROR,
  fatal = RUSTSCAPE_LEVEL_FATAL,
};

/// Something that a program in Verilog-A or digital Verilog wrote.
struct ModelMessage {
  /// In seconds.
  double time = 0.0;
  Level level = Level::output;
  /// Ordinary output has its own line breaks, others have none at the end.
  std::string text;
  /// Where the task stands, or nothing and 0 if this is not known.
  std::optional<std::string> file;
  std::uint32_t line = 0;
};

namespace detail {

inline std::vector<ModelMessage> read(const WrittenHandle &handle) {
  std::size_t count = 0;
  check(rustscape_model_messages_count(handle.get(), &count));
  std::vector<ModelMessage> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_model_message>();
    check(rustscape_model_messages_get(handle.get(), index, &own));
    list.push_back(
        {own.time, static_cast<Level>(own.level), own.text, optional_text(own.file), own.line});
  }
  return list;
}

}  // namespace detail

/// Stops a run or a study from any thread.
class Canceller {
 public:
  /// Makes one for the options of a study.
  Canceller() { detail::check(rustscape_canceller_new(handle_.out())); }

  /// Asks the run to end after its present step, or the study to end soon.
  void cancel() const { detail::check(rustscape_canceller_cancel(handle_.get())); }

  const rustscape_canceller *native() const noexcept { return handle_.get(); }

 private:
  friend class Simulation;
  friend class DigitalSimulation;
  friend class MixedSimulation;
  explicit Canceller(detail::CancellerHandle handle) : handle_(std::move(handle)) {}
  detail::CancellerHandle handle_;
};

/// The state of a simulation at one moment.
class Snapshot {
 public:
  const rustscape_snapshot *native() const noexcept { return handle_.get(); }

 private:
  friend class Simulation;
  Snapshot() = default;
  detail::Handle<rustscape_snapshot, rustscape_snapshot_release> handle_;
};

/// The energy that a component exchanged, in joules.
struct EnergyAccount {
  std::string component;
  /// Whether it is known how much of the energy is stored.
  bool resolved = false;
  double absorbed = 0.0;
  double supplied = 0.0;
  double stored = 0.0;
  double dissipated = 0.0;
  double unresolved = 0.0;
  double exchanged = 0.0;
  double lost = 0.0;
  double gained = 0.0;
  double lowest = 0.0;
  /// The difference to losses that the component declares.
  std::optional<double> mismatch;
  /// What left as heat through thermal ports, minus what entered there.
  double heat = 0.0;
};

/// The energy accounts of all components with ports.
struct Energy {
  std::vector<EnergyAccount> accounts;
  EnergyAccount total;
  /// A table for people.
  std::string text;
};

/// A condition that caused events.
struct EventSource {
  std::uint64_t count = 0;
  std::string component;
  std::string text;
};

/// What a run needed so far.
struct Summary {
  double time = 0.0;
  std::uint64_t steps = 0;
  std::uint64_t rejected_steps = 0;
  std::uint64_t newton_iterations = 0;
  std::uint64_t factorisations = 0;
  std::uint64_t events = 0;
  /// Seconds spent in the simulator.
  double elapsed = 0.0;
  /// The most frequent comes first.
  std::vector<EventSource> sources;
  /// The same for people.
  std::string text;
};

/// One line of an `Explanation`.
struct Reason {
  /// What it is. For a value: `equation`, `term`, `condition`, `variable`,
  /// `share`, `event` or `rate`. For a change: `state`, `input`, `parameter`,
  /// `event`, `signal` or `time`. For a slow stretch: `work`, `limit`, `event`,
  /// `failed` or `component`.
  std::string kind;
  /// The variable, term, equation or condition. Empty if its text is too long to
  /// be useful.
  std::string name;
  std::string component;
  /// Where it was written, or what it was made from. Empty without a place.
  std::string place;
  std::string file;
  /// Counted from one, or 0 without a place in a file.
  std::uint32_t line = 0;
  std::uint32_t column = 0;
  /// What it contributes, or its value, in SI units. For a condition 1 if it holds
  /// and 0 if not.
  std::optional<double> value;
  /// When it happened first, in seconds.
  std::optional<double> time;
  /// How often it happened, or 0 if that has no meaning.
  std::uint64_t count = 0;
  /// The variables to ask about next.
  std::vector<std::string> variables;
  /// 0, or more for reasons behind a `rate`.
  std::uint32_t level = 0;
};

/// Why a run did what it did. Numbers are in SI units.
struct Explanation {
  /// `value`, `change` or `slow`.
  std::string question;
  /// The variable, or an empty text for a slow stretch.
  std::string name;
  std::string component;
  std::string unit;
  std::string si_unit;
  /// What determines a value: `equation`, `group`, `state`, `event`, `input`,
  /// `parameter` or `signal`. Empty for the other questions.
  std::string determination;
  double from = 0.0;
  double to = 0.0;
  /// The value at the beginning of a span. For a slow stretch, the mean step before
  /// it.
  std::optional<double> before;
  /// The value at the end. For a slow stretch, its mean step.
  double after = 0.0;
  /// What the contributions leave of the change, or the terms of the value.
  double remainder = 0.0;
  /// Whether more than a tenth of a change is not explained.
  bool doubtful = false;
  /// Whether the terms add up to the value. If the equation cannot be solved for
  /// the variable, they add up to zero.
  bool solved = true;
  /// For each kind the largest first.
  std::vector<Reason> reasons;
  /// The same for people.
  std::string text;
  /// The same in JSON.
  std::string json;
};

namespace detail {

using ExplanationHandle = Handle<rustscape_explanation, rustscape_explanation_release>;

inline Explanation read(const ExplanationHandle &handle) {
  const auto known = [](double number) {
    return number == number ? std::optional<double>(number) : std::nullopt;
  };
  auto head = sized<rustscape_answer>();
  check(rustscape_explanation_get(handle.get(), &head));
  Explanation found;
  found.question = head.question;
  found.name = head.name;
  found.component = head.component;
  found.unit = head.unit;
  found.si_unit = head.si_unit;
  found.determination = head.determination;
  found.from = head.from;
  found.to = head.to;
  found.before = known(head.before);
  found.after = head.after;
  found.remainder = head.remainder;
  found.doubtful = head.doubtful != 0;
  found.solved = head.solved != 0;
  for (std::size_t index = 0; index < head.reason_count; ++index) {
    auto own = sized<rustscape_reason>();
    check(rustscape_explanation_reason(handle.get(), index, &own));
    Reason reason;
    reason.kind = own.kind;
    reason.name = own.name;
    reason.component = own.component;
    reason.place = own.place;
    reason.file = own.file;
    reason.line = own.line;
    reason.column = own.column;
    reason.value = known(own.value);
    reason.time = known(own.time);
    reason.count = own.count;
    reason.level = own.level;
    for (std::size_t k = 0; k < own.variable_count; ++k) {
      const char *variable = nullptr;
      check(rustscape_explanation_variable(handle.get(), index, k, &variable));
      reason.variables.push_back(variable);
    }
    found.reasons.push_back(std::move(reason));
  }
  const char *text = nullptr;
  check(rustscape_explanation_text(handle.get(), &text));
  found.text = text;
  const char *json = nullptr;
  check(rustscape_explanation_json(handle.get(), &json));
  found.json = json;
  return found;
}

using EnergyHandle = Handle<rustscape_energy, rustscape_energy_release>;
using SummaryHandle = Handle<rustscape_summary, rustscape_summary_release>;

inline Energy read(const EnergyHandle &handle) {
  const auto convert = [](const rustscape_energy_account &own) {
    EnergyAccount account{own.component,  own.resolved != 0, own.absorbed,  own.supplied,
                          own.stored,     own.dissipated,    own.unresolved, own.exchanged,
                          own.lost,       own.gained,        own.lowest,     std::nullopt,
                          own.heat};
    if (own.mismatch == own.mismatch) {
      account.mismatch = own.mismatch;
    }
    return account;
  };
  Energy energy;
  std::size_t count = 0;
  check(rustscape_energy_count(handle.get(), &count));
  auto own = sized<rustscape_energy_account>();
  for (std::size_t index = 0; index < count; ++index) {
    check(rustscape_energy_get(handle.get(), index, &own));
    energy.accounts.push_back(convert(own));
  }
  check(rustscape_energy_total(handle.get(), &own));
  energy.total = convert(own);
  const char *text = nullptr;
  check(rustscape_energy_text(handle.get(), &text));
  energy.text = text;
  return energy;
}

inline Summary read(const SummaryHandle &handle) {
  auto work = sized<rustscape_work>();
  check(rustscape_summary_get(handle.get(), &work));
  Summary summary;
  summary.time = work.time;
  summary.steps = work.steps;
  summary.rejected_steps = work.rejected_steps;
  summary.newton_iterations = work.newton_iterations;
  summary.factorisations = work.factorisations;
  summary.events = work.events;
  summary.elapsed = work.elapsed;
  std::size_t count = 0;
  check(rustscape_summary_source_count(handle.get(), &count));
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_event_source>();
    check(rustscape_summary_source(handle.get(), index, &own));
    summary.sources.push_back({own.count, own.component, own.text});
  }
  const char *text = nullptr;
  check(rustscape_summary_text(handle.get(), &text));
  summary.text = text;
  return summary;
}

}  // namespace detail

/// How well one equation is satisfied.
struct EquationCheck {
  std::string component;
  std::string text;
  bool satisfied = false;
  double error = 0.0;
  double relative_error = 0.0;
};

/// A name with a value in its SI unit.
struct Quantity {
  std::string name;
  std::string unit;
  double value = 0.0;
};

/// An input or adjustable parameter to find, in SI units.
struct Unknown {
  std::string name;
  /// Where to begin, or nothing for the present value.
  std::optional<double> guess = std::nullopt;
  double lower = -std::numeric_limits<double>::infinity();
  double upper = std::numeric_limits<double>::infinity();
};

/// What to hold and what to find, in SI units.
struct Trim {
  /// Variables, or derivatives such as `der(x)`, that must have a value.
  std::vector<std::pair<std::string, double>> fixed;
  /// Inputs and adjustable parameters to find.
  std::vector<Unknown> free;
  /// States that need not rest.
  std::vector<std::string> moving;
};

/// A matrix, stored row by row.
struct Matrix {
  std::size_t rows = 0;
  std::size_t columns = 0;
  std::vector<double> values;

  double operator()(std::size_t row, std::size_t column) const {
    return values.at(row * columns + column);
  }
};

/// A linear model: `dx/dt = A x + B u` and `y = C x + D u`.
struct StateSpace {
  std::vector<Channel> states;
  std::vector<Channel> inputs;
  std::vector<Channel> outputs;
  Matrix a;
  Matrix b;
  Matrix c;
  Matrix d;
};

/// A linear model with all variables of the equations: `E dx/dt = A x + B u` and
/// `y = C x + D u`.
struct Descriptor {
  std::vector<Channel> variables;
  Matrix e;
  Matrix a;
  Matrix b;
  Matrix c;
  Matrix d;
};

/// What a point is needed for. Programs in Verilog-A can ask for this.
enum class Analysis : std::int32_t {
  operating_point = RUSTSCAPE_ANALYSIS_OPERATING_POINT,
  transient = RUSTSCAPE_ANALYSIS_TRANSIENT,
  frequency = RUSTSCAPE_ANALYSIS_FREQUENCY,
  noise = RUSTSCAPE_ANALYSIS_NOISE,
};

/// A source of noise in a model.
struct NoiseSource {
  /// Empty for the model itself.
  std::string component;
  /// Its label, or the name of the source if it has none.
  std::string label;
};

/// The density of the noise at an output, for positive frequencies only, in the
/// square of the SI unit for each hertz.
struct NoiseSpectrum {
  /// In Hz.
  std::vector<double> frequencies;
  Channel output;
  std::optional<Channel> input;
  std::vector<double> density;
  /// The density at the input that would cause that of the output, or nothing if
  /// no input was named. It is infinite where the input has no effect.
  std::optional<std::vector<double>> input_density;
  std::vector<NoiseSource> sources;
  /// What each source adds: a row for each source, a column for each frequency.
  Matrix contributions;
};

/// The noise at an output between two frequencies.
struct NoiseTotal {
  std::pair<double, double> band;
  Channel output;
  /// The root of the mean square in the SI unit of the output.
  double rms = 0.0;
  /// The mean square.
  double power = 0.0;
  std::vector<NoiseSource> sources;
  /// What each source adds to the mean square.
  std::vector<double> powers;
};

/// The response of an output to an input over a range of frequencies.
struct FrequencyResponse {
  /// In Hz.
  std::vector<double> frequencies;
  std::vector<double> real;
  std::vector<double> imaginary;
  std::vector<double> gain_db;
  /// How far the output is ahead, in degrees, without jumps by whole turns.
  std::vector<double> phase;
};

namespace detail {

inline Matrix read(const rustscape_matrix &own) {
  const std::size_t count = own.rows * own.columns;
  Matrix matrix{own.rows, own.columns, {}};
  if (count > 0) {
    matrix.values.assign(own.values, own.values + count);
  }
  return matrix;
}

/// Unknown quantities for the library. The list must stay alive.
class Unknowns {
 public:
  explicit Unknowns(const std::vector<Unknown> &own)
      : names_(own, [](const Unknown &entry) -> const std::string & { return entry.name; }) {
    for (const Unknown &entry : own) {
      guesses_.push_back(entry.guess.value_or(std::numeric_limits<double>::quiet_NaN()));
      lower_.push_back(entry.lower);
      upper_.push_back(entry.upper);
    }
    check(rustscape_unknowns_init(&record_, sizeof record_));
    record_.names = names_.data();
    record_.guesses = guesses_.data();
    record_.lower = lower_.data();
    record_.upper = upper_.data();
    record_.count = names_.size();
  }
  Unknowns(const Unknowns &) = delete;
  Unknowns &operator=(const Unknowns &) = delete;

  const rustscape_unknowns *get() const noexcept { return &record_; }

 private:
  Texts names_;
  std::vector<double> guesses_;
  std::vector<double> lower_;
  std::vector<double> upper_;
  rustscape_unknowns record_{};
};

}  // namespace detail

/// How small changes of outputs follow small changes of inputs.
class Linear {
 public:
  /// What to know about the point, such as conditions on their threshold.
  std::vector<Message> warnings() const {
    return detail::ask(rustscape_linear_warnings, native());
  }

  /// The matrices of the smallest form.
  StateSpace state_space() const {
    detail::Handle<rustscape_state_space, rustscape_state_space_release> space;
    detail::check(rustscape_linear_state_space(native(), space.out()));
    const auto matrix = [&space](std::int32_t which) {
      auto own = detail::sized<rustscape_matrix>();
      detail::check(rustscape_state_space_matrix(space.get(), which, &own));
      return detail::read(own);
    };
    const rustscape_state_space *own = space.get();
    return {detail::ask(rustscape_state_space_states, own),
            detail::ask(rustscape_state_space_inputs, own),
            detail::ask(rustscape_state_space_outputs, own),
            matrix(RUSTSCAPE_STATE_MATRIX_A),
            matrix(RUSTSCAPE_STATE_MATRIX_B),
            matrix(RUSTSCAPE_STATE_MATRIX_C),
            matrix(RUSTSCAPE_STATE_MATRIX_D)};
  }

  /// The matrices with all variables of the equations. They exist also where
  /// there is no state space, but not if a signal is delayed.
  Descriptor descriptor() const {
    detail::Handle<rustscape_descriptor, rustscape_descriptor_release> handle;
    detail::check(rustscape_linear_descriptor(native(), handle.out()));
    const auto matrix = [&handle](std::int32_t which) {
      auto own = detail::sized<rustscape_matrix>();
      detail::check(rustscape_descriptor_matrix(handle.get(), which, &own));
      return detail::read(own);
    };
    const rustscape_descriptor *own = handle.get();
    return {detail::ask(rustscape_descriptor_variables, own),
            matrix(RUSTSCAPE_STATE_MATRIX_E),
            matrix(RUSTSCAPE_STATE_MATRIX_A),
            matrix(RUSTSCAPE_STATE_MATRIX_B),
            matrix(RUSTSCAPE_STATE_MATRIX_C),
            matrix(RUSTSCAPE_STATE_MATRIX_D)};
  }

  /// The poles in radians per second.
  std::vector<std::complex<double>> poles() const {
    return pairs([this](double *real, double *imaginary, std::size_t capacity, std::size_t *count) {
      return rustscape_linear_poles(native(), real, imaginary, capacity, count);
    });
  }

  /// The zeros from an input to an output in radians per second.
  std::vector<std::complex<double>> zeros(const std::string &output,
                                          const std::string &input) const {
    const char *to = detail::text(output);
    const char *from = detail::text(input);
    return pairs([&](double *real, double *imaginary, std::size_t capacity, std::size_t *count) {
      return rustscape_linear_zeros(native(), to, from, real, imaginary, capacity, count);
    });
  }

  /// The response of an output to small oscillations of an input at frequencies
  /// in Hz.
  FrequencyResponse frequency_response(const std::string &output, const std::string &input,
                                       std::vector<double> frequencies) const {
    const std::size_t count = frequencies.size();
    const std::vector<double> room(count);
    FrequencyResponse found{std::move(frequencies), room, room, room, room};
    detail::check(rustscape_linear_frequency_response(
        native(), detail::text(output), detail::text(input), found.frequencies.data(), count,
        found.real.data(), found.imaginary.data(), found.gain_db.data(), found.phase.data()));
    return found;
  }

  const rustscape_linear *native() const noexcept { return handle_.get(); }

 private:
  friend class Simulation;
  Linear() = default;

  template <typename Function>
  static std::vector<std::complex<double>> pairs(Function function) {
    std::size_t count = 0;
    detail::check(function(nullptr, nullptr, 0, &count));
    std::vector<double> real(count);
    std::vector<double> imaginary(count);
    std::vector<std::complex<double>> list;
    if (count > 0) {
      detail::check(function(real.data(), imaginary.data(), count, &count));
    }
    for (std::size_t index = 0; index < count; ++index) {
      list.emplace_back(real[index], imaginary[index]);
    }
    return list;
  }

  detail::Handle<rustscape_linear, rustscape_linear_release> handle_;
};

/// Frequencies in Hz that grow by a constant factor, with about `per_decade` of
/// them for each factor of ten. Throws if the range makes no sense or there
/// would be more than ten million.
inline std::vector<double> logarithmic(double from, double to, std::uint32_t per_decade) {
  return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
    return rustscape_logarithmic(from, to, per_decade, list, capacity, count);
  });
}

/// How a random value is distributed.
class Distribution {
 public:
  /// Every value between two bounds is equally likely.
  static Distribution uniform(double lower, double upper) {
    return Distribution({RUSTSCAPE_DISTRIBUTION_KIND_UNIFORM, 0.0, 0.0, lower, upper});
  }
  static Distribution normal(double mean, double deviation) {
    return Distribution({RUSTSCAPE_DISTRIBUTION_KIND_NORMAL, mean, deviation, -infinity, infinity});
  }
  /// Positive values whose natural logarithm is normal with this deviation.
  static Distribution log_normal(double median, double deviation) {
    return Distribution(
        {RUSTSCAPE_DISTRIBUTION_KIND_LOG_NORMAL, median, deviation, -infinity, infinity});
  }
  /// The same distribution without the values outside two bounds.
  Distribution within(double lower, double upper) const {
    Distribution cut = *this;
    // A bound that is not a number is kept, so that the library refuses it.
    cut.own_.lower = own_.lower >= lower ? own_.lower : lower;
    cut.own_.upper = own_.upper <= upper ? own_.upper : upper;
    return cut;
  }

 private:
  friend class Design;
  static constexpr double infinity = std::numeric_limits<double>::infinity();
  explicit Distribution(rustscape_distribution own) : own_(own) {}
  rustscape_distribution own_;
};

/// The samples of a study: values for adjustable parameters and inputs.
class Design {
 public:
  /// Every combination. The last name changes fastest.
  static Design grid(const std::vector<std::pair<std::string, std::vector<double>>> &axes) {
    const detail::Texts names(axes, [](const auto &axis) -> const std::string & {
      return axis.first;
    });
    std::vector<const double *> values;
    std::vector<std::size_t> counts;
    for (const auto &axis : axes) {
      values.push_back(axis.second.data());
      counts.push_back(axis.second.size());
    }
    Design design;
    detail::check(rustscape_design_grid(names.data(), values.data(), counts.data(), names.size(),
                                        design.handle_.out()));
    return design;
  }

  /// The given combinations, each with one value for each name.
  static Design list(const std::vector<std::string> &names,
                     const std::vector<std::vector<double>> &rows) {
    std::vector<double> table;
    for (const std::vector<double> &row : rows) {
      if (row.size() != names.size()) {
        throw detail::simple_error("invalid-argument",
                                   "each sample needs one value for each name");
      }
      table.insert(table.end(), row.begin(), row.end());
    }
    const detail::Texts texts(names);
    Design design;
    detail::check(rustscape_design_list(texts.data(), texts.size(), table.data(), rows.size(),
                                        design.handle_.out()));
    return design;
  }

  /// Independent random values. The same seed always gives the same samples.
  static Design random(std::uint64_t seed, std::size_t count,
                       const std::vector<std::pair<std::string, Distribution>> &parameters) {
    const detail::Texts names(parameters, [](const auto &own) -> const std::string & {
      return own.first;
    });
    std::vector<rustscape_distribution> shapes;
    for (const auto &own : parameters) {
      shapes.push_back(own.second.own_);
    }
    Design design;
    detail::check(rustscape_design_random(seed, count, names.data(), shapes.data(), names.size(),
                                          design.handle_.out()));
    return design;
  }

  /// The number of samples.
  std::size_t size() const {
    std::size_t count = 0;
    detail::check(rustscape_design_count(native(), &count));
    return count;
  }

  /// The values of a sample in the order of the names.
  std::vector<double> sample(std::size_t index) const {
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_design_sample(native(), index, list, capacity, count);
    });
  }

  const rustscape_design *native() const noexcept { return handle_.get(); }

 private:
  Design() = default;
  detail::Handle<rustscape_design, rustscape_design_release> handle_;
};

/// How a study is computed. None of this changes its numbers.
struct SweepOptions {
  /// Number of threads, or 0 for one on each processor.
  std::size_t threads = 0;
  /// Whether to keep the results of each run.
  bool keep = false;
  /// Stops the study from another thread.
  const Canceller *canceller = nullptr;
  /// Is told how many samples are finished, and how many there are. If it
  /// throws, the study stops and the caller gets the exception.
  std::function<void(std::size_t, std::size_t)> progress;
};

/// How a sample ended.
enum class SampleOutcome : std::int32_t {
  done = RUSTSCAPE_SAMPLE_OUTCOME_DONE,
  failed = RUSTSCAPE_SAMPLE_OUTCOME_FAILED,
  cancelled = RUSTSCAPE_SAMPLE_OUTCOME_CANCELLED,
};

/// One sample of a study.
struct Sample {
  SampleOutcome outcome = SampleOutcome::cancelled;
  /// The values that were tried, in the order of the names of the design.
  std::vector<double> values;
  /// The variables at the end in SI units; empty if it was not computed.
  std::vector<double> outputs;
  /// The results, if they were to be kept.
  std::optional<Results> results;
  /// Why it failed.
  std::optional<Error> error;
  /// The exception of a function of the program, if this was the reason.
  std::exception_ptr original;
};

/// A fault that a part of a model states.
struct Fault {
  struct Parameter {
    std::string name;
    /// What it is if nothing else is chosen.
    std::string value;
    std::string description;
  };
  /// Its name with that of its part, such as `lamp.burnt`.
  std::string name;
  std::string description;
  /// Whether it can grow slowly.
  bool grows = false;
  std::vector<Parameter> parameters;
};

/// The begin or the end of a fault.
struct FaultChange {
  std::string fault;
  /// In seconds. For a condition, it is the time when it became true.
  double time = 0.0;
  bool began = false;
};

/// What `Project::fault_study` computes.
struct FaultStudy {
  /// The component, or nothing for the only one.
  std::string component;
  /// Parameters and start values that all runs change.
  std::vector<std::pair<std::string, std::string>> overrides;
  /// One for each run besides the healthy one, such as `lamp.burnt(from = 2 ms)`.
  /// With ` + ` between them, several faults act together. Without any, each
  /// fault that the parts state has a run.
  std::vector<std::string> cases;
  /// Values at the end, such as `motor.i`, or the largest or smallest during the
  /// run, such as `max(motor.i)`. Without any, the outputs of the model.
  std::vector<std::string> outputs;
  CompileOptions compile;
  Options run;
  SweepOptions sweep;
};

/// One run of a study of faults.
struct FaultCase {
  /// The faults as they were given. Empty for the first run, which has none.
  std::string faults;
  SampleOutcome outcome = SampleOutcome::cancelled;
  /// The outputs in SI units; empty if the run did not come to its end.
  std::vector<double> values;
  /// When a fault first began, and when the last one ended.
  std::optional<double> began;
  std::optional<double> ended;
  std::vector<FaultChange> changes;
  /// The results, if they were to be kept.
  std::optional<Results> results;
  /// Why it failed.
  std::optional<Error> error;
};

/// The healthy run and those with faults, in the order of the cases. It can move,
/// but not be copied.
struct FaultTable {
  std::vector<Channel> outputs;
  std::vector<FaultCase> cases;

  /// The text of a file in CSV.
  std::string to_csv(Units units = Units::declared) const {
    return written(rustscape_fault_table_csv, units);
  }
  /// The text of a file in JSON.
  std::string to_json(Units units = Units::declared) const {
    return written(rustscape_fault_table_json, units);
  }
  /// A text for people, with short numbers.
  std::string to_text(Units units = Units::declared) const {
    return written(rustscape_fault_table_text, units);
  }

 private:
  friend class Project;
  using Writer = rustscape_status (*)(const rustscape_fault_table *, std::int32_t, const char **);

  std::string written(Writer writer, Units units) const {
    const char *text = nullptr;
    detail::check(writer(handle_.get(), static_cast<std::int32_t>(units),
                         &text));
    return text;
  }

  detail::Handle<rustscape_fault_table, rustscape_fault_table_release> handle_;
};

namespace detail {
using FaultChangesHandle = Handle<rustscape_fault_changes, rustscape_fault_changes_release>;
inline std::vector<FaultChange> read(const FaultChangesHandle &handle) {
  std::size_t count = 0;
  check(rustscape_fault_changes_count(handle.get(), &count));
  std::vector<FaultChange> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_fault_change>();
    check(rustscape_fault_changes_get(handle.get(), index, &own));
    list.push_back({own.fault, own.time, own.began != 0});
  }
  return list;
}
}  // namespace detail

/// What to see of a run, and how fast it goes.
struct WatchOptions {
  /// Patterns of variables whose values are in each picture. They need not be
  /// recorded.
  std::vector<std::string> variables;
  /// The most pictures in a second of the clock.
  double rate = 60.0;
  /// Seconds of the model in a second of the clock. Without it, the run is as
  /// fast as it can be.
  std::optional<double> pace;
  /// Whether the run waits at its start until `Watch::resume`.
  bool paused = false;
};

/// Where a body is and how it is turned.
struct Pose {
  /// The place of its origin in m, with z upwards.
  std::array<double, 3> position{};
  /// A unit quaternion with the real part first.
  std::array<double, 4> turn{};
};

/// What a run was doing when a picture was made.
enum class RunState : std::int32_t {
  running = RUSTSCAPE_RUN_STATE_RUNNING,
  paused = RUSTSCAPE_RUN_STATE_PAUSED,
  /// It is not being advanced: it has reached a time, ended or failed.
  resting = RUSTSCAPE_RUN_STATE_RESTING,
};

/// A run at one moment.
struct Picture {
  /// The time in the model, in seconds.
  double time = 0.0;
  /// Where the bodies are, in the order of `Watch::bodies`.
  std::vector<Pose> places;
  /// The values in SI units, in the order of `Watch::variables`.
  std::vector<double> values;
  /// How many seconds of the clock the run is behind its pace.
  double behind = 0.0;
  RunState state = RunState::running;
  /// Counts the pictures of the run from one. Some are missing for whoever is
  /// too slow for them.
  std::uint64_t number = 0;
};

/// A change of an input or an adjustable parameter during a run.
struct InputChange {
  /// In seconds.
  double time = 0.0;
  std::string name;
  /// In the SI unit.
  double value = 0.0;
};

namespace detail {
using InputChangesHandle = Handle<rustscape_input_changes, rustscape_input_changes_release>;

inline std::vector<InputChange> read(const InputChangesHandle &handle) {
  std::size_t count = 0;
  check(rustscape_input_changes_count(handle.get(), &count));
  std::vector<InputChange> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_input_change>();
    check(rustscape_input_changes_get(handle.get(), index, &own));
    list.push_back({own.time, own.name, own.value});
  }
  return list;
}

inline InputChangesHandle made(const std::vector<InputChange> &changes) {
  std::vector<double> times;
  std::vector<double> values;
  for (const InputChange &own : changes) {
    times.push_back(own.time);
    values.push_back(own.value);
  }
  const Texts names(changes, [](const InputChange &own) -> const std::string & { return own.name; });
  const double nothing = 0.0;
  InputChangesHandle handle;
  check(rustscape_input_changes_new(times.empty() ? &nothing : times.data(), names.data(),
                                    values.empty() ? &nothing : values.data(), changes.size(),
                                    handle.out()));
  return handle;
}
}  // namespace detail

/// The text of a file with changes, which loses nothing. The command line reads
/// it too.
inline std::string write_changes(const std::vector<InputChange> &changes) {
  const detail::InputChangesHandle handle = detail::made(changes);
  const char *text = nullptr;
  detail::check(rustscape_input_changes_text(handle.get(), &text));
  return text;
}

/// Reads the text of a file with changes.
inline std::vector<InputChange> read_changes(const std::string &text) {
  detail::InputChangesHandle handle;
  detail::check(rustscape_input_changes_read(detail::text(text), handle.out()));
  return detail::read(handle);
}

/// Looks at a run while another thread advances it, or between the parts of an
/// advance. Any thread can use it, but only one at a time can take pictures.
/// When it is gone, the run waits no more.
class Watch {
 public:
  /// The names of the bodies, with the path of their mechanism.
  std::vector<std::string> bodies() const {
    return detail::ask(rustscape_watch_bodies, native());
  }
  /// The variables whose values are in each picture.
  std::vector<Channel> variables() const {
    return detail::ask(rustscape_watch_variables, native());
  }

  /// The newest picture, unless it was taken already. This never waits.
  std::optional<Picture> latest() {
    PictureHandle picture;
    detail::check(rustscape_watch_latest(native(), picture.out()));
    return read(picture);
  }
  /// The newest picture that was not taken yet. If there is none, this waits
  /// for one, at most so many seconds. The run must go on in another thread.
  std::optional<Picture> wait(double seconds) {
    PictureHandle picture;
    detail::check(rustscape_watch_wait(native(), seconds, picture.out()));
    return read(picture);
  }
  /// Whether there will be no more pictures.
  bool is_over() const {
    std::int32_t over = 0;
    detail::check(rustscape_watch_is_over(native(), &over));
    return over != 0;
  }

  /// Lets the run wait after its present step.
  void pause() { detail::check(rustscape_watch_pause(handle_.get())); }
  /// Lets the run go on.
  void resume() { detail::check(rustscape_watch_resume(handle_.get())); }
  bool is_paused() const {
    std::int32_t paused = 0;
    detail::check(rustscape_watch_is_paused(native(), &paused));
    return paused != 0;
  }

  /// Chooses how many seconds of the model go by in a second of the clock.
  void set_pace(std::optional<double> pace) {
    detail::check(rustscape_watch_set_pace(handle_.get(), detail::chosen(pace)));
  }
  std::optional<double> pace() const {
    double pace = 0.0;
    detail::check(rustscape_watch_pace(native(), &pace));
    return pace == 0.0 ? std::nullopt : std::optional(pace);
  }

  /// Changes an input or an adjustable parameter from the moment on that the
  /// run shows. The run notes it among `Simulation::changes`.
  void set(const std::string &name, double value, const std::string &unit = {}) {
    detail::check(rustscape_watch_set(handle_.get(), detail::text(name), value,
                                      detail::text_or_null(unit)));
  }

  const rustscape_watch *native() const noexcept { return handle_.get(); }

 private:
  friend class Simulation;
  using PictureHandle = detail::Handle<rustscape_picture, rustscape_picture_release>;
  Watch() = default;

  static std::optional<Picture> read(const PictureHandle &handle) {
    if (!handle) {
      return std::nullopt;
    }
    auto moment = detail::sized<rustscape_moment>();
    detail::check(rustscape_picture_moment(handle.get(), &moment));
    Picture picture;
    picture.time = moment.time;
    picture.behind = moment.behind;
    picture.state = static_cast<RunState>(moment.state);
    picture.number = moment.number;
    const double *numbers = nullptr;
    std::size_t count = 0;
    detail::check(rustscape_picture_places(handle.get(), &numbers, &count));
    for (std::size_t at = 0; at + 7 <= count; at += 7) {
      const double *own = numbers + at;
      picture.places.push_back({{own[0], own[1], own[2]}, {own[3], own[4], own[5], own[6]}});
    }
    detail::check(rustscape_picture_values(handle.get(), &numbers, &count));
    picture.values.assign(numbers, numbers + count);
    return picture;
  }

  detail::Handle<rustscape_watch, rustscape_watch_release> handle_;
};

/// Outputs at chosen times, and their derivatives by parameters.
struct Sensitivities {
  std::vector<double> times;
  std::vector<Channel> outputs;
  std::vector<Channel> parameters;
  /// A row for each time and a column for each output, in SI units.
  Matrix values;
  /// For each time, a row for each output and a column for each parameter.
  std::vector<Matrix> slopes;
  std::vector<Message> warnings;

  /// The derivative of an output by a parameter at every time.
  std::vector<double> of(const std::string &output, const std::string &parameter) const {
    const std::size_t row = position(outputs, output);
    const std::size_t column = position(parameters, parameter);
    std::vector<double> list;
    for (const Matrix &own : slopes) {
      list.push_back(own(row, column));
    }
    return list;
  }

 private:
  static std::size_t position(const std::vector<Channel> &list, const std::string &name) {
    for (std::size_t index = 0; index < list.size(); ++index) {
      if (list[index].name == name) {
        return index;
      }
    }
    throw detail::simple_error("unknown-name", "nothing was computed for `" + name + "`");
  }
};

/// Measured values of one variable during one run.
struct Measurement {
  std::string output;
  /// Times in seconds with values in SI units.
  std::vector<std::pair<double, double>> points;
  /// How large errors of the values are, as a standard deviation.
  std::optional<double> deviation = std::nullopt;
};

/// When a search ends.
struct FitOptions {
  std::size_t evaluations = 100;
  double tolerance = 1e-8;
  double confidence = 0.95;
};

/// A parameter that was found, in SI units.
struct Estimate {
  std::string name;
  std::string unit;
  double value = 0.0;
  /// Nothing if the measurements do not determine it or it ended at a bound.
  std::optional<double> deviation;
  std::optional<std::pair<double, double>> interval;
  bool is_at_bound = false;
};

/// A difference that is left.
struct Residual {
  /// Which simulation, and which of its measurements.
  std::size_t trial = 0;
  std::size_t measurement = 0;
  double time = 0.0;
  double measured = 0.0;
  double computed = 0.0;
};

/// The parameters with which a model agrees best with measurements.
struct Fit {
  std::vector<Estimate> parameters;
  Matrix covariance;
  std::vector<Residual> residuals;
  double sum_of_squares = 0.0;
  std::size_t evaluations = 0;
  bool converged = false;
  std::vector<Message> warnings;
};

/// How a variable meets a value.
enum class Way : std::int32_t {
  either = RUSTSCAPE_WAY_EITHER,
  rising = RUSTSCAPE_WAY_RISING,
  falling = RUSTSCAPE_WAY_FALLING,
};

/// A number that sums up a run, in SI units.
class Measure {
 public:
  /// The value of a variable or adjustable parameter at the end of the run.
  static Measure end(std::string name) { return {std::move(name), RUSTSCAPE_MEASURE_KIND_END}; }
  /// Its largest value at any time, also between the steps.
  static Measure largest(std::string name) {
    return {std::move(name), RUSTSCAPE_MEASURE_KIND_LARGEST};
  }
  /// Its smallest value at any time.
  static Measure smallest(std::string name) {
    return {std::move(name), RUSTSCAPE_MEASURE_KIND_SMALLEST};
  }
  /// Its mean over the time of the run.
  static Measure mean(std::string name) { return {std::move(name), RUSTSCAPE_MEASURE_KIND_MEAN}; }
  /// Its integral over the time of the run.
  static Measure integral(std::string name) {
    return {std::move(name), RUSTSCAPE_MEASURE_KIND_INTEGRAL};
  }
  /// The time in seconds at which it first meets a value.
  static Measure reaches(std::string name, double level, Way way = Way::either) {
    Measure own(std::move(name), RUSTSCAPE_MEASURE_KIND_REACHES);
    own.level_ = level;
    own.way_ = way;
    return own;
  }

  /// The struct of the C interface. It needs this object for its name.
  rustscape_measure native() const {
    rustscape_measure own{};
    detail::check(rustscape_measure_init(&own, sizeof own, detail::text(name_),
                                         static_cast<std::int32_t>(kind_)));
    own.level = level_;
    own.way = static_cast<std::int32_t>(way_);
    return own;
  }

 private:
  Measure(std::string name, rustscape_measure_kind kind) : name_(std::move(name)), kind_(kind) {}

  std::string name_;
  rustscape_measure_kind kind_;
  double level_ = 0.0;
  Way way_ = Way::either;
};

/// Something that is chosen as a whole, such as a motor from a catalogue.
struct Part {
  std::string name;
  /// Parameters and inputs with their values in SI units.
  std::vector<std::pair<std::string, double>> values;
  /// Parameters with texts as values, such as `{"R", "4.7 kOhm"}`. These need
  /// `Project::optimise`.
  std::vector<std::pair<std::string, std::string>> settings = {};
};

/// A question about a design: what can be chosen, what it is for, and what must
/// hold. All numbers are in SI units.
class DesignProblem {
 public:
  DesignProblem() { detail::check(rustscape_design_problem_new(handle_.out())); }

  /// A parameter or input can have any value from one to another.
  DesignProblem &between(const std::string &name, double lower, double upper) {
    detail::check(rustscape_design_problem_between(native(), detail::text(name), lower, upper));
    return *this;
  }
  /// A parameter is a whole number from one to another.
  DesignProblem &whole(const std::string &name, std::int64_t lower, std::int64_t upper) {
    detail::check(rustscape_design_problem_whole(native(), detail::text(name), lower, upper));
    return *this;
  }
  /// A parameter has one of some values.
  DesignProblem &list(const std::string &name, const std::vector<double> &values) {
    detail::check(rustscape_design_problem_list(native(), detail::text(name), values.data(),
                                                values.size()));
    return *this;
  }
  /// One of some parts is chosen.
  DesignProblem &parts(const std::string &name, const std::vector<Part> &parts) {
    for (const Part &part : parts) {
      const Values values(part.values);
      const detail::Pairs settings(part.settings);
      detail::check(rustscape_design_problem_part(
          native(), detail::text(name), detail::text(part.name), values.names.data(),
          values.numbers.data(), values.numbers.size(), settings.names(), settings.values(),
          settings.size()));
    }
    return *this;
  }
  /// The first start begins with this value of a parameter that was added, or
  /// with the part that has this number, and not with the present value.
  DesignProblem &guess(const std::string &name, double value) {
    detail::check(rustscape_design_problem_guess(native(), detail::text(name), value));
    return *this;
  }

  /// A measure shall be small. With several cases, the worst one counts. With two
  /// goals, the answer is a curve of designs of which none is better than
  /// another in both.
  DesignProblem &minimise(const Measure &measure) {
    return goal(measure, false, RUSTSCAPE_OVER_WORST, {});
  }
  /// The mean of all cases shall be small.
  DesignProblem &minimise_mean(const Measure &measure) {
    return goal(measure, false, RUSTSCAPE_OVER_MEAN, {});
  }
  /// A measure shall be small in one case.
  DesignProblem &minimise_in(const std::string &name, const Measure &measure) {
    return goal(measure, false, RUSTSCAPE_OVER_CASE, name);
  }
  /// A measure shall be large.
  DesignProblem &maximise(const Measure &measure) {
    return goal(measure, true, RUSTSCAPE_OVER_WORST, {});
  }
  /// The mean of all cases shall be large.
  DesignProblem &maximise_mean(const Measure &measure) {
    return goal(measure, true, RUSTSCAPE_OVER_MEAN, {});
  }
  /// A measure shall be large in one case.
  DesignProblem &maximise_in(const std::string &name, const Measure &measure) {
    return goal(measure, true, RUSTSCAPE_OVER_CASE, name);
  }

  /// A measure must be between two values, each of which can be missing.
  ///
  /// `tolerance` is how far it may be beyond nevertheless, and by default a part
  /// of 1e-5 of the value. `only_in` names the only case for which this must
  /// hold; if it is empty, all do.
  DesignProblem &limit(const Measure &measure, std::optional<double> lower,
                       std::optional<double> upper, std::optional<double> tolerance = std::nullopt,
                       const std::string &only_in = {}) {
    constexpr double infinity = std::numeric_limits<double>::infinity();
    // A tolerance below zero is a mistake, and stands for none in C.
    const double wrong = std::numeric_limits<double>::quiet_NaN();
    const double within = tolerance ? (*tolerance < 0.0 ? wrong : *tolerance) : -1.0;
    const rustscape_measure own = measure.native();
    detail::check(rustscape_design_problem_limit(native(), &own, lower.value_or(-infinity),
                                                 upper.value_or(infinity), within,
                                                 detail::text_or_null(only_in)));
    return *this;
  }
  /// A measure must not be above a value.
  DesignProblem &at_most(const Measure &measure, double upper) {
    return limit(measure, std::nullopt, upper);
  }
  /// A measure must not be below a value.
  DesignProblem &at_least(const Measure &measure, double lower) {
    return limit(measure, lower, std::nullopt);
  }

  /// The design has to work also with these values of parameters and inputs.
  DesignProblem &in_case(const std::string &name,
                         const std::vector<std::pair<std::string, double>> &given) {
    const Values values(given);
    detail::check(rustscape_design_problem_case(native(), detail::text(name), values.names.data(),
                                                values.numbers.data(), values.numbers.size()));
    return *this;
  }

  /// The object of the C interface.
  rustscape_design_problem *native() const noexcept { return handle_.get(); }

 private:
  struct Values {
    explicit Values(const std::vector<std::pair<std::string, double>> &own)
        : names(own, [](const auto &pair) -> const std::string & { return pair.first; }) {
      for (const auto &pair : own) {
        numbers.push_back(pair.second);
      }
    }
    detail::Texts names;
    std::vector<double> numbers;
  };

  DesignProblem &goal(const Measure &measure, bool large, rustscape_over over,
                      const std::string &name) {
    const rustscape_measure own = measure.native();
    detail::check(rustscape_design_problem_goal(native(), &own, large ? 1 : 0,
                                                static_cast<std::int32_t>(over),
                                                detail::text(name)));
    return *this;
  }

  detail::Handle<rustscape_design_problem, rustscape_design_problem_release> handle_;
};

/// How far a search has come.
struct SearchProgress {
  /// How many runs have ended, and how many of them failed.
  std::size_t runs = 0;
  std::size_t failed = 0;
  /// The first goal of the best design so far, if there is one and it is not a
  /// time that never came.
  std::optional<double> goal;
  /// Whether this design keeps all limits.
  bool kept = false;
  /// Its parameters in the order of the question, or the numbers of parts. Empty
  /// before the first design.
  std::vector<double> design;
};

/// How to search. `threads`, `progress` and `canceller` do not change the
/// answer, unless the search is cancelled.
struct OptimiseOptions {
  /// From how many places the search with derivatives starts.
  std::size_t starts = 8;
  /// Chooses the random numbers.
  std::uint64_t seed = 1;
  /// About how many runs the search may take.
  std::size_t runs = 20000;
  /// Up to so many combinations of whole numbers, lists and parts are all
  /// computed.
  std::size_t combinations = 10000;
  /// How many designs a curve for two goals has.
  std::size_t points = 11;
  /// A search ends when parameters change by less than this part of their range.
  double tolerance = 1e-6;
  /// Number of threads, or 0 for one on each processor.
  std::size_t threads = 0;
  /// Ends the search early, from another thread or from `progress`. The best
  /// design so far is then the answer.
  const Canceller *canceller = nullptr;
  /// Is told how far the search has come, by one thread at a time, which need not
  /// be the one that began it. If it throws, the search ends and the caller gets
  /// the exception.
  std::function<void(const SearchProgress &)> progress;
};

/// What was measured in one case.
struct Reading {
  /// Nothing if a variable never met the value whose time was asked for.
  std::optional<double> value;
  /// The time to which it belongs, for an extreme or a time.
  std::optional<double> time;
};

/// An end of the range of a parameter.
enum class RangeEnd : std::int32_t { lower = -1, upper = 1 };

/// A design in which only one parameter differs.
struct Neighbour {
  /// The value of this parameter, or the number of the part.
  double value = 0.0;
  /// The name of the part.
  std::optional<std::string> part;
  /// All goals; empty if a run failed or a time never came.
  std::vector<double> goals;
  bool kept = false;
};

/// A parameter of a design that was found.
struct FoundParameter {
  std::string name;
  /// Its SI unit; empty for a choice of parts.
  std::string unit;
  /// Its value, or the number of the part.
  double value = 0.0;
  std::optional<std::string> part;
  /// The end of its range at which it is.
  std::optional<RangeEnd> at;
  /// How much each goal changes for each unit of the parameter. Empty for whole
  /// numbers, lists and parts, and if a goal is a time that never came.
  std::vector<double> slopes;
  /// The nearest other choices, or all other parts.
  std::vector<Neighbour> neighbours;
};

/// A goal of a design that was found.
struct FoundGoal {
  /// Nothing for a time that never came.
  std::optional<double> value;
  /// The position of the case that it belongs to, or nothing for a mean.
  std::optional<std::size_t> in_case;
  /// The measure in each case.
  std::vector<Reading> readings;
};

/// A limit of a design that was found.
struct FoundLimit {
  /// The limit in words.
  std::string text;
  /// The measure in each case.
  std::vector<Reading> readings;
  bool kept = false;
  /// The position of the case in which the measure is closest to a value that is
  /// not allowed, or farthest beyond it.
  std::size_t in_case = 0;
  /// How far it is from there, or below zero if it is beyond.
  std::optional<double> margin;
  /// Whether the goal would be better without the limit.
  bool decides = false;
  /// How much the first goal changes for each unit by which the value of the
  /// limit grows, if this is known.
  std::optional<double> price;
};

/// A design that was found.
struct FoundDesign {
  std::vector<FoundParameter> parameters;
  std::vector<FoundGoal> goals;
  std::vector<FoundLimit> limits;
  /// Whether it keeps all limits.
  bool kept = false;

  /// The value of a parameter, or the number of the part.
  double value(const std::string &name) const {
    for (const FoundParameter &own : parameters) {
      if (own.name == name) {
        return own.value;
      }
    }
    throw detail::simple_error("unknown-name", "nothing was chosen for `" + name + "`");
  }
};

/// A design that could not be computed.
struct FailedDesign {
  std::vector<double> values;
  /// The position of the case.
  std::size_t in_case = 0;
  std::vector<Message> errors;
};

/// Why a search ended.
enum class Ending : std::int32_t {
  complete = RUSTSCAPE_ENDING_COMPLETE,
  settled = RUSTSCAPE_ENDING_SETTLED,
  runs_used = RUSTSCAPE_ENDING_RUNS_USED,
  stopped = RUSTSCAPE_ENDING_STOPPED,
};

/// How much of all possible designs was seen.
enum class Coverage : std::int32_t {
  /// Only some designs were computed. A better one can exist.
  searched = RUSTSCAPE_COVERAGE_SEARCHED,
  /// All combinations were computed, so no better one exists.
  all = RUSTSCAPE_COVERAGE_ALL,
  /// The best continuous parameters were searched for each combination.
  each = RUSTSCAPE_COVERAGE_EACH,
};

/// The answer to a question about a design, in SI units.
struct Optimum {
  /// The best design, or a curve for two goals. If no design keeps all limits, it
  /// is the one that comes closest.
  std::vector<FoundDesign> designs;
  /// The positions of limits that cannot all be kept together, if no design was
  /// found that does.
  std::vector<std::size_t> conflict;
  Ending ending = Ending::settled;
  Coverage coverage = Coverage::searched;
  /// How many combinations of whole numbers, lists and parts there are, unless
  /// designs were only searched.
  std::size_t combinations = 0;
  /// How many searches were started, and how many ended at a design as good as
  /// the answer.
  std::size_t starts = 0;
  std::size_t reached = 0;
  /// How many runs were made, and how many of them failed.
  std::size_t runs = 0;
  std::size_t failed = 0;
  /// Some of the designs that failed.
  std::vector<FailedDesign> failures;
  /// What to know about the answer.
  std::vector<Message> notes;
  /// Everything for people.
  std::string text;

  /// The best design; with two goals, that with the best first goal.
  const FoundDesign &best() const { return designs.front(); }
  /// Whether the best design keeps all limits.
  bool kept() const { return best().kept; }
};

namespace detail {

/// Copies complex numbers whose count is not known before.
template <typename Function>
std::vector<std::complex<double>> copy_complex(Function function) {
  std::size_t count = 0;
  check(function(nullptr, nullptr, 0, &count));
  std::vector<double> real(count);
  std::vector<double> imaginary(count);
  if (count > 0) {
    check(function(real.data(), imaginary.data(), count, &count));
  }
  std::vector<std::complex<double>> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    list.emplace_back(real[index], imaginary[index]);
  }
  return list;
}

/// Complex numbers for the library.
class Parts {
 public:
  explicit Parts(const std::vector<std::complex<double>> &own) {
    real_.reserve(own.size());
    imaginary_.reserve(own.size());
    for (const std::complex<double> &number : own) {
      real_.push_back(number.real());
      imaginary_.push_back(number.imag());
    }
  }

  const double *real() const noexcept { return real_.data(); }
  const double *imaginary() const noexcept { return imaginary_.data(); }
  std::size_t size() const noexcept { return real_.size(); }

 private:
  std::vector<double> real_;
  std::vector<double> imaginary_;
};

/// Copies a text whose length is not known before.
template <typename Function>
std::string copy_text(Function function) {
  std::size_t length = 0;
  check(function(nullptr, 0, &length));
  std::string text(length + 1, '\0');
  check(function(text.data(), text.size(), &length));
  text.resize(length);
  return text;
}

/// A number, or nothing for one that is not known.
inline std::optional<double> number(double own) {
  // Only numbers that are not NaN equal themselves.
  return own == own ? std::optional<double>(own) : std::nullopt;
}

}  // namespace detail

/// A component for runs over time that was made from a network or a line.
struct TimeModel {
  /// Its text in Scape.
  std::string text;
  /// The largest difference of an S-parameter from what it stands for, and the frequency
  /// in Hz where it is.
  double error = 0.0;
  double worst = 0.0;
  /// The number of its states.
  std::size_t states = 0;
  /// The delay of each mode of a line in seconds.
  std::vector<double> delays;
};

namespace detail {

using TimeModelHandle = Handle<rustscape_time_model, rustscape_time_model_release>;

inline TimeModel read(const TimeModelHandle &handle) {
  auto own = sized<rustscape_time_model_info>();
  check(rustscape_time_model_get(handle.get(), &own));
  const Numbers delays(own.delays, own.delay_count);
  return {own.text, own.error, own.worst, own.states, {delays.begin(), delays.end()}};
}

}  // namespace detail

/// The stability and the largest gains of a two-port at one frequency.
struct Stability {
  /// The frequency in Hz.
  double frequency = 0.0;
  /// The factor K of Rollett.
  double k = 0.0;
  /// The size of the determinant of the S-parameters.
  double delta = 0.0;
  /// Above 1, no passive parts at the ports can cause oscillation: seen from the load, and
  /// from the source.
  double mu = 0.0;
  double mu_source = 0.0;
  /// The largest gain with both ports matched as a ratio of powers, or nothing if `mu` is
  /// not above 1.
  std::optional<double> available_gain;
  /// `|S21/S12|`.
  double stable_gain = 0.0;
};

/// The noise that a two-port adds at one frequency, for a source with 290 K.
struct NoiseParameters {
  /// The frequency in Hz.
  double frequency = 0.0;
  /// The noise figure in decibels for a source with the reference of the port, and the
  /// least of any source.
  double figure = 0.0;
  double minimum_figure = 0.0;
  /// The least noise factor, as a ratio.
  double minimum = 0.0;
  /// The reflection of the source that gives it.
  std::complex<double> best_source;
  /// The equivalent noise resistance in ohms.
  double resistance = 0.0;
};

/// How a Touchstone file is written. What is empty has its default.
struct TouchstoneOptions {
  /// `1`, with one reference for all ports, or `2`.
  std::string version = {};
  /// `S`, `Y`, `Z`, `H` or `G`.
  std::string parameter = {};
  /// `RI`, `MA` or `DB`.
  std::string format = {};
  /// The unit of the frequencies: `Hz`, `kHz`, `MHz` or `GHz`.
  std::string unit = {};
  /// The number of digits; without it, all that a number needs.
  std::optional<std::size_t> digits = {};
};

/// How closely a component for runs over time follows a network. What is empty has its
/// default.
struct TimeOptions {
  /// The largest difference that an S-parameter may have.
  std::optional<double> error = {};
  /// The most poles.
  std::optional<std::size_t> poles = {};
  /// How far above 1 the largest gain of the network may be.
  std::optional<double> gain = {};
};

/// The S-parameters of a circuit over frequency.
///
/// Ports count from 1, and a pair of ports names first where a wave goes and then where it
/// comes from.
class Network {
 public:
  /// Reads a Touchstone file. The number of ports of an older file is the number in the
  /// ending of its name, as in `filter.s2p`.
  static Network open(const std::string &path) {
    Network network;
    detail::check(rustscape_network_open(detail::text(path), network.handle_.out()));
    return network;
  }
  /// Reads the text of a Touchstone file with a name such as `filter.s2p`.
  static Network from_text(const std::string &name, const std::string &text) {
    Network network;
    detail::check(rustscape_network_from_text(detail::text(name), detail::text(text),
                                              network.handle_.out()));
    return network;
  }
  /// Makes a network from matrices that follow each other, each row by row, with the
  /// reference of each port in ohms. `parameter` is `S`, `Y`, `Z`, `H`, `G` or `ABCD`.
  static Network from_matrices(const std::vector<double> &frequencies,
                               const std::vector<std::complex<double>> &references,
                               const std::vector<std::complex<double>> &matrices,
                               const std::string &parameter = "S") {
    if (matrices.size() != frequencies.size() * references.size() * references.size()) {
      throw detail::simple_error("invalid-argument",
                                 "the matrices do not fit the frequencies and references");
    }
    const detail::Parts ports(references);
    const detail::Parts numbers(matrices);
    Network network;
    detail::check(rustscape_network_from_matrices(
        frequencies.data(), frequencies.size(), ports.real(), ports.imaginary(), ports.size(),
        detail::text(parameter), numbers.real(), numbers.imaginary(), network.handle_.out()));
    return network;
  }

  /// The names of the ports: components of a model, or numbers.
  std::vector<std::string> ports() const {
    std::size_t count = 0;
    detail::check(rustscape_network_port_count(native(), &count));
    std::vector<std::string> list;
    for (std::size_t index = 0; index < count; ++index) {
      const char *name = nullptr;
      detail::check(rustscape_network_port_name(native(), index, &name));
      list.emplace_back(name);
    }
    return list;
  }
  /// The frequencies in Hz. They belong to the network.
  Numbers frequencies() const {
    const double *data = nullptr;
    std::size_t count = 0;
    detail::check(rustscape_network_frequencies(native(), &data, &count));
    return Numbers(data, count);
  }
  /// The reference impedances of the ports in ohms.
  std::vector<std::complex<double>> references() const {
    return detail::copy_complex([&](double *real, double *imaginary, std::size_t capacity,
                                    std::size_t *count) {
      return rustscape_network_references(native(), real, imaginary, capacity, count);
    });
  }
  /// What to know, such as frequencies that a file does not have.
  std::vector<Message> warnings() const {
    return detail::ask(rustscape_network_warnings, native());
  }

  /// One element of the matrices at each frequency.
  std::vector<std::complex<double>> element(std::size_t to, std::size_t from,
                                            const std::string &parameter = "S") const {
    const char *kind = detail::text(parameter);
    return detail::copy_complex([&](double *real, double *imaginary, std::size_t capacity,
                                    std::size_t *count) {
      return rustscape_network_element(native(), kind, to, from, real, imaginary, capacity, count);
    });
  }
  /// The size of an S-parameter in decibels at each frequency.
  std::vector<double> decibels(std::size_t to, std::size_t from) const {
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_network_decibels(native(), to, from, list, capacity, count);
    });
  }
  /// The delay of a group of waves in seconds at each frequency, NaN where nothing passes.
  std::vector<double> group_delay(std::size_t to, std::size_t from) const {
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_network_group_delay(native(), to, from, list, capacity, count);
    });
  }
  /// The largest factor between waves that go out and that come in, at each frequency.
  /// Above 1, the network gives out power.
  std::vector<double> largest_gains() const {
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_network_largest_gains(native(), list, capacity, count);
    });
  }

  /// The stability of a two-port at each frequency.
  std::vector<Stability> stability() const {
    detail::Handle<rustscape_stability_list, rustscape_stability_list_release> handle;
    detail::check(rustscape_network_list_stability(native(), handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_stability_list_count(handle.get(), &count));
    std::vector<Stability> list;
    list.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_stability>();
      detail::check(rustscape_stability_list_get(handle.get(), index, &own));
      list.push_back({own.frequency, own.k, own.delta, own.mu, own.mu_source,
                      detail::number(own.available_gain), own.stable_gain});
    }
    return list;
  }

  /// The noise from a port to another: at each frequency if a simulation was asked for
  /// noise, and at those of the noise data of a file.
  std::vector<NoiseParameters> noise(std::size_t to = 2, std::size_t from = 1) const {
    detail::Handle<rustscape_noise_list, rustscape_noise_list_release> handle;
    detail::check(rustscape_network_list_noise(native(), to, from, handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_noise_list_count(handle.get(), &count));
    std::vector<NoiseParameters> list;
    list.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_noise_parameters>();
      detail::check(rustscape_noise_list_get(handle.get(), index, &own));
      list.push_back({own.frequency, own.figure, own.minimum_figure, own.minimum,
                      {own.best_source_real, own.best_source_imaginary}, own.resistance});
    }
    return list;
  }

  /// The same circuit for other references in ohms, one for each port or one for all.
  Network renormalised(const std::vector<std::complex<double>> &references) const {
    const detail::Parts own(references);
    Network network;
    detail::check(rustscape_network_renormalised(native(), own.real(), own.imaginary(),
                                                 own.size(), network.handle_.out()));
    return network;
  }
  /// Port 2 of this two-port connected with port 1 of the next one, without noise.
  Network then(const Network &next) const {
    Network network;
    detail::check(rustscape_network_then(native(), next.native(), network.handle_.out()));
    return network;
  }

  /// The text of a Touchstone file, with the noise of a two-port.
  std::string text(const TouchstoneOptions &options = TouchstoneOptions()) const {
    const rustscape_touchstone_options own = choices(options);
    return detail::copy_text([&](char *text, std::size_t capacity, std::size_t *length) {
      return rustscape_network_text(native(), &own, text, capacity, length);
    });
  }
  /// Writes a Touchstone file, whose name should end in `.s2p` for two ports.
  void save(const std::string &path, const TouchstoneOptions &options = TouchstoneOptions()) const {
    const rustscape_touchstone_options own = choices(options);
    detail::check(rustscape_network_save(native(), detail::text(path), &own));
  }

  /// Makes a component with this name for runs over time from a network that gives out no
  /// power. It is causal and never gives out more energy than it got.
  TimeModel over_time(const std::string &name, const TimeOptions &options = TimeOptions()) const {
    rustscape_time_options own;
    detail::check(rustscape_time_options_init(&own, sizeof own));
    own.error = options.error.value_or(own.error);
    own.poles = options.poles.value_or(own.poles);
    own.gain = options.gain.value_or(own.gain);
    detail::TimeModelHandle handle;
    detail::check(
        rustscape_network_over_time(native(), detail::text(name), &own, handle.out()));
    return detail::read(handle);
  }

  const rustscape_network *native() const noexcept { return handle_.get(); }

 private:
  friend class Line;
  friend class Simulation;
  Network() = default;

  /// Choices for the library. The original must stay alive.
  static rustscape_touchstone_options choices(const TouchstoneOptions &options) {
    rustscape_touchstone_options own;
    detail::check(rustscape_touchstone_options_init(&own, sizeof own));
    own.version = detail::text_or_null(options.version);
    own.parameter = detail::text_or_null(options.parameter);
    own.format = detail::text_or_null(options.format);
    own.unit = detail::text_or_null(options.unit);
    if (options.digits) {
      // The library refuses a number that is too large, and 0 would be the default.
      own.digits = *options.digits == 0 ? std::numeric_limits<std::size_t>::max()
                                        : *options.digits;
    }
    return own;
  }

  detail::Handle<rustscape_network, rustscape_network_release> handle_;
};

/// What a part of a model such as `rf.two_port` does.
struct NetworkFile {
  /// The name of the part.
  std::string component;
  /// The network, which must stay alive.
  const Network *network = nullptr;
  /// The values at the ends of the network also count beyond its frequencies.
  bool hold = false;
  /// The temperature in K of a passive network without noise data.
  std::optional<double> temperature = {};
};

/// How S-parameters are computed.
struct RadioOptions {
  /// Parts that do what networks say.
  std::vector<NetworkFile> files = {};
  /// Computes noise too.
  bool noise = false;
  /// Computes exact group delays too.
  bool group_delay = false;
  /// The temperature of parts with losses in K.
  double temperature = 290.0;
  /// Temperatures of single parts by their names.
  std::vector<std::pair<std::string, double>> temperatures = {};
};

/// A board with strips. Lengths are in metres.
struct Board {
  /// The relative permittivity.
  double permittivity = 1.0;
  /// The thickness of the board, or the distance of both planes for strip lines.
  double height = 0.0;
  /// The thickness of the metal, 0 for a very thin one.
  double thickness = 0.0;
  double loss_tangent = 0.0;
  /// The conductivity of the metal in S/m.
  double conductivity = std::numeric_limits<double>::infinity();
  /// The roughness of the metal, as its effective value.
  double roughness = 0.0;
};

/// The losses of a line that is given by its impedances.
struct LineLosses {
  /// The resistance of each conductor in ohms for each metre.
  double resistance = 0.0;
  /// What the skin effect adds, in ohms for each metre and root of a hertz.
  double skin = 0.0;
  /// The conductance of each conductor in siemens for each metre.
  double conductance = 0.0;
  double loss_tangent = 0.0;
  /// The frequency in Hz where it has this loss tangent.
  double frequency = 1e9;
};

/// What a wave on a line does at one frequency.
struct LineWave {
  /// The impedance in ohms, without losses.
  double impedance = 0.0;
  /// The effective permittivity.
  double permittivity = 0.0;
  /// The attenuation by the metal and by the board in nepers for each metre. One neper is
  /// 8.686 dB.
  double conductor = 0.0;
  double dielectric = 0.0;
  /// The length of a wave in metres.
  double wavelength = 0.0;
};

/// How closely a component for runs over time follows a line.
struct LineOptions {
  /// The highest frequency in Hz that matters. It is needed.
  double highest = 0.0;
  /// The frequency in Hz whose impedance and speed a line on a board has over time;
  /// without it, the highest one.
  std::optional<double> at = {};
  /// The largest difference that an S-parameter may have.
  std::optional<double> error = {};
  /// The most poles of each mode.
  std::optional<std::size_t> poles = {};
};

/// A line for radio circuits that is the same everywhere along its length. Lengths are in
/// metres.
class Line {
 public:
  /// A line on a board from its width. `kind` is `microstrip`, `coupled-microstrip`,
  /// `stripline`, `coupled-stripline`, `coplanar` or `coplanar-backed`. The gap is that
  /// between two strips, or on both sides of a coplanar one.
  static Line on_board(const std::string &kind, const Board &board, double width,
                       std::optional<double> gap = std::nullopt) {
    const rustscape_board own = given(board);
    Line line;
    detail::check(rustscape_line_on_board(detail::text(kind), &own, width, detail::chosen(gap),
                                          line.handle_.out()));
    return line;
  }
  /// The line on a board that has an impedance in ohms at a frequency in Hz: a `microstrip`,
  /// a `stripline`, or a `coupled-microstrip` for those of the even and of the odd mode.
  static Line with_impedances(const std::string &kind, const Board &board,
                              const std::vector<double> &impedances, double frequency) {
    const rustscape_board own = given(board);
    Line line;
    detail::check(rustscape_line_with_impedances(detail::text(kind), &own, impedances.data(),
                                                 impedances.size(), frequency,
                                                 line.handle_.out()));
    return line;
  }
  /// A line from its impedance in ohms and its effective permittivity, or from both numbers
  /// of the even and then of the odd mode.
  static Line uniform(const std::vector<double> &impedances,
                      const std::vector<double> &permittivities,
                      const LineLosses &losses = LineLosses()) {
    if (impedances.size() != permittivities.size()) {
      throw detail::simple_error("invalid-argument",
                                 "each impedance needs one effective permittivity");
    }
    rustscape_line_losses own;
    detail::check(rustscape_line_losses_init(&own, sizeof own));
    own.resistance = losses.resistance;
    own.skin = losses.skin;
    own.conductance = losses.conductance;
    own.loss_tangent = losses.loss_tangent;
    own.frequency = losses.frequency;
    Line line;
    detail::check(rustscape_line_uniform(impedances.data(), permittivities.data(),
                                         impedances.size(), &own, line.handle_.out()));
    return line;
  }

  /// Its kind, or `uniform` if it was given by impedances.
  std::string kind() const { return info().kind; }
  /// The width of a strip, if it has one.
  std::optional<double> width() const { return detail::number(info().width); }
  /// The gap between two strips, or beside a coplanar one.
  std::optional<double> gap() const { return detail::number(info().gap); }
  /// The number of conductors.
  std::size_t conductors() const { return info().conductor_count; }
  /// How much longer a microstrip seems that ends open.
  std::optional<double> open_end() const { return detail::number(info().open_end); }

  /// The waves at a frequency in Hz: one, or the even and the odd mode of two conductors.
  std::vector<LineWave> waves(double frequency) const {
    std::vector<LineWave> list;
    const std::size_t count = conductors();
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_line_wave>();
      detail::check(rustscape_line_wave_at(native(), frequency, index, &own));
      list.push_back(
          {own.impedance, own.permittivity, own.conductor, own.dielectric, own.wavelength});
    }
    return list;
  }
  /// Where formulas are used outside of their range between two frequencies in Hz.
  std::vector<Message> warnings(double lowest, double highest) const {
    detail::MessagesHandle handle;
    detail::check(rustscape_line_warnings(native(), lowest, highest, handle.out()));
    return detail::read(handle);
  }

  /// The S-parameters of a piece. Ports 1 and 2 are the near and the far end of the first
  /// conductor, 3 and 4 those of the second. There is a reference in ohms for each port, or
  /// one for all.
  Network network(double length, const std::vector<double> &frequencies,
                  const std::vector<std::complex<double>> &references = {50.0}) const {
    const detail::Parts own(references);
    Network network;
    detail::check(rustscape_line_network(native(), length, frequencies.data(), frequencies.size(),
                                         own.real(), own.imaginary(), own.size(),
                                         network.handle_.out()));
    return network;
  }
  /// Makes a component with this name for runs over time from a piece.
  TimeModel over_time(const std::string &name, double length, const LineOptions &options) const {
    rustscape_line_options own;
    detail::check(rustscape_line_options_init(&own, sizeof own, options.highest));
    own.at = options.at.value_or(own.at);
    own.error = options.error.value_or(own.error);
    own.poles = options.poles.value_or(own.poles);
    detail::TimeModelHandle handle;
    detail::check(
        rustscape_line_over_time(native(), detail::text(name), length, &own, handle.out()));
    return detail::read(handle);
  }

  const rustscape_line *native() const noexcept { return handle_.get(); }

 private:
  Line() = default;

  static rustscape_board given(const Board &board) {
    rustscape_board own;
    detail::check(rustscape_board_init(&own, sizeof own, board.permittivity, board.height));
    own.thickness = board.thickness;
    own.loss_tangent = board.loss_tangent;
    own.conductivity = board.conductivity;
    own.roughness = board.roughness;
    return own;
  }

  rustscape_line_info info() const {
    auto own = detail::sized<rustscape_line_info>();
    detail::check(rustscape_line_get(native(), &own));
    return own;
  }

  detail::Handle<rustscape_line, rustscape_line_release> handle_;
};

/// A wave for an input: `mean + amplitude cos(2 pi frequency t + phase)`, in the SI unit of
/// the input and in radians.
struct Drive {
  std::string input;
  double amplitude = 0.0;
  double frequency = 0.0;
  double phase = 0.0;
  double mean = 0.0;
};

/// Which state that repeats to look for.
struct PeriodicOptions {
  /// The highest harmonic to keep, for all tones or for each. Without one, 20 with one tone
  /// and 7 with two.
  std::vector<std::uint32_t> harmonics = {};
  /// Of the products of two tones, keeps those with `|a| + |b|` up to this number.
  std::optional<std::uint32_t> order = {};
  /// The variable that shows the oscillation of a model that oscillates by itself.
  std::string oscillation = {};
  /// Waves for inputs. Several for one input are added.
  std::vector<Drive> drives = {};
  /// How exact the equations are solved.
  std::optional<double> tolerance = {};
  /// The most iterations of one attempt.
  std::optional<std::uint32_t> iterations = {};
  /// Least number of moments in each period at which the equations are evaluated.
  std::optional<std::uint32_t> points = {};
};

/// A product of tones at the frequency `a f1 + b f2`. A single number is a harmonic of one
/// tone.
struct Product {
  Product(std::int32_t harmonic) noexcept : a(harmonic) {}  // NOLINT: meant to convert
  Product(std::int32_t first, std::int32_t second) noexcept : a(first), b(second) {}

  std::int32_t a = 0;
  std::int32_t b = 0;
};

/// An error relative to how far a variable moves, and that variable.
struct Share {
  double value = 0.0;
  std::string variable;
};

/// How well a periodic state was computed.
struct PeriodicAccuracy {
  /// The largest amplitude among the harmonics that were left out.
  std::optional<Share> omitted;
  /// By how much they would change an amplitude that was kept.
  std::optional<Share> truncation;
  /// By how much more moments in a period would change an amplitude.
  std::optional<Share> aliasing;
  /// The amplitude of the highest harmonics that were kept.
  Share highest;
  /// The largest error of an equation, relative to its terms. 0 if all
  /// hold within the tolerance.
  double residual = 0.0;
};

/// How far a run moved away from a periodic state in its first and in its last period.
struct Followed {
  Share first;
  Share last;
};

/// A state that repeats, from `Simulation::periodic_state`.
///
/// It is a solution of the equations. There can be others, and it is not known whether a real
/// system would stay in this one. Amplitudes are peak values: a variable is the sum of the
/// real parts of `X exp(j 2 pi f t)`, so a cosine has the phase 0.
class PeriodicState {
 public:
  /// The frequencies of the tones in Hz. That of an oscillator was found.
  Numbers tones() const {
    const double *data = nullptr;
    std::size_t count = 0;
    detail::check(rustscape_periodic_state_tones(native(), &data, &count));
    return Numbers(data, count);
  }
  /// The products that were kept with their frequencies in Hz, which rise. The first is the
  /// mean.
  std::vector<std::pair<Product, double>> products() const {
    std::size_t count = 0;
    detail::check(rustscape_periodic_state_product_count(native(), &count));
    std::vector<std::pair<Product, double>> list;
    list.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
      Product product(0);
      double frequency = 0.0;
      detail::check(rustscape_periodic_state_product(native(), index, &product.a, &product.b,
                                                     &frequency));
      list.emplace_back(product, frequency);
    }
    return list;
  }
  /// The names of all variables that have a spectrum.
  std::vector<std::string> names() const {
    return detail::ask(rustscape_periodic_state_names, native());
  }
  /// The SI unit of a variable.
  std::string unit(const std::string &name) const {
    const char *own = detail::text(name);
    return detail::copy_text([&](char *text, std::size_t capacity, std::size_t *length) {
      return rustscape_periodic_state_unit(native(), own, text, capacity, length);
    });
  }

  /// The amplitudes of a variable for all products.
  std::vector<std::complex<double>> spectrum(const std::string &name,
                                             const std::string &unit = {}) const {
    const char *own = detail::text(name);
    const char *wanted = detail::text_or_null(unit);
    return detail::copy_complex([&](double *real, double *imaginary, std::size_t capacity,
                                    std::size_t *count) {
      return rustscape_periodic_state_spectrum(native(), own, wanted, real, imaginary, capacity,
                                               count);
    });
  }
  /// The amplitude of one product in a variable.
  std::complex<double> amplitude(const std::string &name, Product product,
                                 const std::string &unit = {}) const {
    double real = 0.0;
    double imaginary = 0.0;
    detail::check(rustscape_periodic_state_amplitude(native(), detail::text(name), product.a,
                                                     product.b, detail::text_or_null(unit), &real,
                                                     &imaginary));
    return {real, imaginary};
  }
  /// The value of a variable at a time in seconds.
  double value(const std::string &name, double time, const std::string &unit = {}) const {
    double value = 0.0;
    detail::check(rustscape_periodic_state_value(native(), detail::text(name), time,
                                                 detail::text_or_null(unit), &value));
    return value;
  }
  /// A variable over one period of the slowest tone: times and values.
  std::pair<std::vector<double>, std::vector<double>> waveform(const std::string &name,
                                                               std::uint32_t points = 200,
                                                               const std::string &unit = {}) const {
    std::vector<double> times(points);
    std::vector<double> values(points);
    detail::check(rustscape_periodic_state_waveform(native(), detail::text(name),
                                                    detail::text_or_null(unit), points,
                                                    times.data(), values.data()));
    return {std::move(times), std::move(values)};
  }
  /// The mean power in W of a voltage and a current for all products.
  std::vector<double> power(const std::string &across, const std::string &through) const {
    const char *first = detail::text(across);
    const char *second = detail::text(through);
    return detail::copy([&](double *list, std::size_t capacity, std::size_t *count) {
      return rustscape_periodic_state_power(native(), first, second, list, capacity, count);
    });
  }
  /// The amplitude of a product in one variable divided by that of a product in another, in
  /// SI units: the gain of an amplifier or of a conversion.
  std::complex<double> gain(const std::string &output, Product to, const std::string &input,
                            Product from) const {
    double real = 0.0;
    double imaginary = 0.0;
    detail::check(rustscape_periodic_state_gain(native(), detail::text(output), to.a, to.b,
                                                detail::text(input), from.a, from.b, &real,
                                                &imaginary));
    return {real, imaginary};
  }

  /// How well the state was computed.
  PeriodicAccuracy accuracy() const {
    auto own = detail::sized<rustscape_periodic_accuracy>();
    detail::check(rustscape_periodic_state_accuracy(native(), &own));
    const auto share = [](double value, const char *variable) -> std::optional<Share> {
      return value == value ? std::optional<Share>(made(value, variable)) : std::nullopt;
    };
    return {share(own.omitted, own.omitted_variable),
            share(own.truncation, own.truncation_variable),
            share(own.aliasing, own.aliasing_variable),
            made(own.highest, own.highest_variable), own.residual};
  }
  /// What may be wrong with the state.
  std::vector<Message> warnings() const {
    return detail::ask(rustscape_periodic_state_warnings, native());
  }

  const rustscape_periodic_state *native() const noexcept { return handle_.get(); }

 private:
  friend class Simulation;
  PeriodicState() = default;

  static Share made(double value, const char *variable) {
    return {value, variable == nullptr ? "" : variable};
  }

  detail::Handle<rustscape_periodic_state, rustscape_periodic_state_release> handle_;
};

struct OperatingPoint;

namespace detail {
struct SampleCaller;
}

/// One run of a compiled model, which can pause, change its inputs, go back and
/// be analysed. It can move to another thread, but only one can use it at a time.
class Simulation {
 public:
  /// Sets an input or an adjustable parameter from the present time on.
  void set(const std::string &name, double value, const std::string &unit = {}) {
    detail::check(rustscape_simulation_set(native(), detail::text(name), value,
                                           detail::text_or_null(unit)));
  }

  /// Lets an input grow at a constant rate for each second.
  void set_ramp(const std::string &name, double value, double rate, const std::string &unit = {}) {
    detail::check(rustscape_simulation_set_ramp(native(), detail::text(name), value, rate,
                                                detail::text_or_null(unit)));
  }

  /// Lets a fault begin now that was chosen with `from = call`. Its name is
  /// without values, such as `lamp.burnt`.
  void start_fault(const std::string &fault) {
    detail::check(rustscape_simulation_start_fault(native(), detail::text(fault)));
  }
  /// Ends a fault that was chosen with `from = call`.
  void end_fault(const std::string &fault) {
    detail::check(rustscape_simulation_end_fault(native(), detail::text(fault)));
  }
  /// When faults began and ended until now.
  std::vector<FaultChange> fault_changes() const {
    detail::FaultChangesHandle handle;
    detail::check(rustscape_simulation_fault_changes(native(), handle.out()));
    return detail::read(handle);
  }

  /// Lets a function supply an input, until the input is set again.
  void set_input_function(const std::string &name, InputFunction function) {
    const char *own_name = detail::text(name);
    function.give([&](const rustscape_input_function *own) {
      return rustscape_simulation_set_input_function(native(), own_name, own);
    });
  }

  /// The same with a function that is sampled a hundred times until `stop`.
  void set_input_function(const std::string &name, std::function<double(double)> function) {
    set_input_function(name, InputFunction(std::move(function)));
  }

  /// Supplies a function that the equations of the model call, in SI units.
  void set_function(const std::string &name, std::function<double(Numbers)> function) {
    const char *own_name = detail::text(name);
    if (!function) {
      throw detail::simple_error("invalid-argument", "the function is empty");
    }
    auto *user = new detail::EquationFunction(std::move(function));
    detail::check(rustscape_simulation_set_function(native(), own_name,
                                                    detail::rustscape_hpp_equation, user,
                                                    detail::rustscape_hpp_release_equation));
  }

  /// Finds the values that the run starts from. Advancing does this too.
  void start() { detail::check(rustscape_simulation_start(native())); }

  /// Advances to a time. If this throws, the simulation stays at the last good
  /// step, its results can be read, and it can go on once the cause is gone.
  Progress advance_to(double time) {
    std::int32_t progress = 0;
    detail::check(rustscape_simulation_advance_to(native(), time, &progress));
    return static_cast<Progress>(progress);
  }

  /// Advances by a time.
  Progress advance_by(double time) {
    std::int32_t progress = 0;
    detail::check(rustscape_simulation_advance_by(native(), time, &progress));
    return static_cast<Progress>(progress);
  }

  /// Advances to the `stop` time of the options.
  Progress run() {
    std::int32_t progress = 0;
    detail::check(rustscape_simulation_run(native(), &progress));
    return static_cast<Progress>(progress);
  }

  /// Advances to a time, but returns after about so many seconds of the clock,
  /// for a program that has something else to do in between. Nothing means that
  /// there is more to do: call it again with the same time. The results do not
  /// depend on how often it returns.
  std::optional<Progress> advance_for(double time, double seconds) {
    std::int32_t done = 0;
    std::int32_t progress = 0;
    detail::check(rustscape_simulation_advance_for(native(), time, seconds, &done, &progress));
    return done != 0 ? std::optional(static_cast<Progress>(progress)) : std::nullopt;
  }

  /// Lets somebody look at the run while it goes on. This never changes the
  /// results. An earlier watch gets no more pictures.
  Watch watch(const WatchOptions &options = {}) {
    const detail::Texts variables(options.variables);
    rustscape_watch_options own{};
    detail::check(rustscape_watch_options_init(&own, sizeof own));
    own.variables = variables.data();
    own.variable_count = variables.size();
    own.rate = options.rate;
    own.pace = detail::chosen(options.pace);
    own.paused = options.paused ? 1 : 0;
    Watch watch;
    detail::check(rustscape_simulation_watch(native(), &own, watch.handle_.out()));
    return watch;
  }

  /// The changes of inputs and adjustable parameters since the start, as far as
  /// they took place while somebody watched or came from `repeat`.
  std::vector<InputChange> changes() const {
    detail::InputChangesHandle handle;
    detail::check(rustscape_simulation_changes(native(), handle.out()));
    return detail::read(handle);
  }

  /// Lets changes happen that `changes` of another run returned. With the same
  /// compiled model, options, inputs and advances, all results are the same to
  /// the last bit.
  void repeat(const std::vector<InputChange> &changes) {
    const detail::InputChangesHandle handle = detail::made(changes);
    detail::check(rustscape_simulation_repeat(native(), handle.get()));
  }

  /// Lets everything happen that the model does at the end, such as
  /// `@(final_step)` in Verilog-A. The run is over then.
  void finish() { detail::check(rustscape_simulation_finish(native())); }

  /// Takes what the model has written since the start or the last call.
  std::vector<ModelMessage> take_messages() {
    detail::WrittenHandle handle;
    detail::check(rustscape_simulation_take_messages(native(), handle.out()));
    return detail::read(handle);
  }

  /// The present time in seconds.
  double time() const {
    double time = 0.0;
    detail::check(rustscape_simulation_time(native(), &time));
    return time;
  }

  bool is_started() const {
    std::int32_t started = 0;
    detail::check(rustscape_simulation_is_started(native(), &started));
    return started != 0;
  }

  /// The network between the ports of the model for small changes around the present
  /// values, at frequencies in Hz that rise. `operating_point()` gives a point at rest.
  ///
  /// A port is a component `rf.port` of the package `rf`, or another one with the
  /// parameters `port_number` and `R`.
  Network s_parameters(const std::vector<double> &frequencies,
                       const RadioOptions &options = RadioOptions()) const {
    std::vector<rustscape_radio_file> files;
    for (const NetworkFile &file : options.files) {
      rustscape_radio_file own{};
      own.component = detail::text(file.component);
      own.network = file.network == nullptr ? nullptr : file.network->native();
      own.hold = file.hold ? 1 : 0;
      // The library takes 0 for no choice, but a part can have 0 K.
      own.temperature = file.temperature.value_or(0.0);
      if (file.temperature && own.temperature == 0.0) {
        own.temperature = std::numeric_limits<double>::denorm_min();
      }
      files.push_back(own);
    }
    std::vector<rustscape_part_temperature> temperatures;
    for (const auto &[component, temperature] : options.temperatures) {
      temperatures.push_back({detail::text(component), temperature});
    }
    rustscape_radio_options own;
    detail::check(rustscape_radio_options_init(&own, sizeof own));
    own.files = files.data();
    own.file_count = files.size();
    own.noise = options.noise ? 1 : 0;
    own.group_delay = options.group_delay ? 1 : 0;
    own.temperature = options.temperature;
    own.temperatures = temperatures.data();
    own.temperature_count = temperatures.size();
    Network network;
    detail::check(rustscape_simulation_s_parameters(native(), frequencies.data(),
                                                    frequencies.size(), &own,
                                                    network.handle_.out()));
    return network;
  }

  /// Finds a state that repeats with one frequency in Hz or two, by harmonic balance with
  /// the present inputs and parameters. For an oscillator, the frequency is a guess.
  PeriodicState periodic_state(const std::vector<double> &tones,
                               const PeriodicOptions &options = PeriodicOptions()) const {
    std::vector<rustscape_drive> drives;
    for (const Drive &drive : options.drives) {
      drives.push_back({detail::text(drive.input), drive.amplitude, drive.frequency, drive.phase,
                        drive.mean});
    }
    rustscape_periodic_request own;
    detail::check(rustscape_periodic_request_init(&own, sizeof own));
    own.tones = tones.data();
    own.tone_count = tones.size();
    own.harmonics = options.harmonics.data();
    own.harmonic_count = options.harmonics.size();
    own.drives = drives.data();
    own.drive_count = drives.size();
    own.oscillation = detail::text_or_null(options.oscillation);
    own.order = options.order.value_or(own.order);
    own.iterations = options.iterations.value_or(own.iterations);
    own.tolerance = options.tolerance.value_or(own.tolerance);
    own.points = options.points.value_or(own.points);
    PeriodicState state;
    detail::check(rustscape_simulation_periodic_state(native(), &own, state.handle_.out()));
    return state;
  }

  /// Runs the model over time from a state for some periods. If the difference grows, a
  /// real system would leave the state. The simulation stays as it is.
  Followed follow_periodic(const PeriodicState &state, std::uint32_t periods) const {
    auto own = detail::sized<rustscape_followed>();
    detail::check(rustscape_simulation_follow_periodic(native(), state.native(), periods, &own));
    return {PeriodicState::made(own.first, own.first_variable),
            PeriodicState::made(own.last, own.last_variable)};
  }

  /// The present value of a variable, input or adjustable parameter.
  double value(const std::string &name, const std::string &unit = {}) const {
    double value = 0.0;
    detail::check(rustscape_simulation_value(native(), detail::text(name),
                                             detail::text_or_null(unit), &value));
    return value;
  }

  /// Saves the present state. This is cheap.
  Snapshot snapshot() const {
    Snapshot snapshot;
    detail::check(rustscape_simulation_snapshot(native(), snapshot.handle_.out()));
    return snapshot;
  }

  /// Returns to a saved state, any number of times.
  void restore(const Snapshot &snapshot) {
    detail::check(rustscape_simulation_restore(native(), snapshot.native()));
  }

  /// Something that stops this simulation from another thread.
  Canceller canceller() const {
    detail::CancellerHandle handle;
    detail::check(rustscape_simulation_canceller(native(), handle.out()));
    return Canceller(std::move(handle));
  }

  /// The results so far. They never change, even if the simulation goes on.
  Results results() const {
    detail::ResultsHandle handle;
    detail::check(rustscape_simulation_results(native(), handle.out()));
    return Results(std::move(handle));
  }

  /// Writes a page in HTML that shows the mechanisms of the model in motion,
  /// with plots of the recorded variables that match the patterns. All is in this
  /// one file, which works without a network. Without a title, it has the name of
  /// the model.
  void save_view(const std::string &path, const std::vector<std::string> &plots = {},
                 const std::optional<std::string> &title = std::nullopt) const {
    const detail::Texts patterns(plots);
    detail::check(rustscape_simulation_save_view(native(), detail::text(path), patterns.data(),
                                                 patterns.size(),
                                                 title ? detail::text(*title) : nullptr));
  }

  /// The energy accounts so far, for a run with the option `energy`.
  Energy energy() const {
    detail::EnergyHandle handle;
    detail::check(rustscape_simulation_energy(native(), handle.out()));
    return detail::read(handle);
  }
  /// Steps, iterations, events and elapsed time so far.
  Summary summary() const {
    detail::SummaryHandle handle;
    detail::check(rustscape_simulation_summary(native(), handle.out()));
    return detail::read(handle);
  }

  /// Why a variable has its value at a time in seconds: the equation that
  /// determines it, with its terms. The run is made again up to this time, so
  /// functions of the program must give the same results again; the simulation
  /// itself stays as it is.
  Explanation explain_value(const std::string &name, double time) const {
    detail::ExplanationHandle handle;
    detail::check(rustscape_simulation_explain_value(native(), detail::text(name), time,
                                                     handle.out()));
    return detail::read(handle);
  }
  /// What a change of a variable over a span in seconds comes from: states that
  /// were changing already, inputs, the time and events. The contributions and the
  /// remainder add up to the change.
  Explanation explain_change(const std::string &name, double from, double to) const {
    detail::ExplanationHandle handle;
    detail::check(rustscape_simulation_explain_change(native(), detail::text(name), from, to,
                                                      handle.out()));
    return detail::read(handle);
  }
  /// What made a span of the run slow: which variables limited the steps, which
  /// events came again and again, and which equations could not be solved at once.
  Explanation explain_slow(double from, double to) const {
    detail::ExplanationHandle handle;
    detail::check(rustscape_simulation_explain_slow(native(), from, to, handle.out()));
    return detail::read(handle);
  }

  /// Problems that did not prevent the run, with those of the model.
  std::vector<Message> warnings() const {
    return detail::ask<rustscape_messages, rustscape_simulation>(rustscape_simulation_warnings,
                                                                 native());
  }

  /// Finds values at which every state of the model rests.
  OperatingPoint operating_point() const;
  /// The same for an analysis of small signals or noise around the point. This
  /// makes a difference only for programs in Verilog-A that ask for it.
  OperatingPoint operating_point_for(Analysis analysis) const;
  /// Finds inputs and parameters that hold the model in a wanted condition.
  OperatingPoint trim(const Trim &request) const;

  /// The linear model of small changes around the present values, from inputs or
  /// adjustable parameters to variables.
  Linear linearise(const std::vector<std::string> &inputs,
                   const std::vector<std::string> &outputs) const {
    const detail::Texts from(inputs);
    const detail::Texts to(outputs);
    Linear linear;
    detail::check(rustscape_simulation_linearise(native(), from.data(), from.size(), to.data(),
                                                 to.size(), linear.handle_.out()));
    return linear;
  }

  /// Computes a run to `stop` for each sample, and keeps outputs at the end.
  std::vector<Sample> sweep(const Design &design, const std::vector<std::string> &outputs,
                            const SweepOptions &options = SweepOptions()) const;

  /// Calls a function for each sample, with a run that has the values of the
  /// sample and has not started yet, to study for example operating points. It
  /// returns `count` numbers, which become the outputs of the sample.
  ///
  /// Several threads call it at the same time unless the options say otherwise.
  /// The run exists only during the call. If the function throws, only its sample
  /// fails, which gets the exception. The option `keep` has no effect.
  std::vector<Sample> sweep_with(const Design &design, std::size_t count,
                                 const std::function<std::vector<double>(Simulation &)> &function,
                                 const SweepOptions &options = SweepOptions()) const;

  /// The density of the noise at an output, and referred to an input unless its
  /// name is empty. Frequencies are in Hz.
  NoiseSpectrum noise(const std::string &output, const std::string &input,
                      std::vector<double> frequencies) const;
  /// The noise at an output between two frequencies in Hz.
  NoiseTotal noise_total(const std::string &output, double lowest, double highest) const;
  /// The oscillation of an output that sources such as `ac_stim("ac", 1)` in
  /// Verilog-A cause together, with amplitudes in its SI unit.
  FrequencyResponse stimulated(const std::string &output, const std::string &analysis,
                               std::vector<double> frequencies) const;

  /// Computes how outputs along a run depend on adjustable parameters and inputs.
  Sensitivities sensitivities(const std::vector<std::string> &outputs,
                              const std::vector<std::string> &parameters,
                              std::vector<double> times) const;

  /// Finds the parameters with which this simulation agrees best with
  /// measurements.
  Fit fit(const std::vector<Measurement> &measurements, const std::vector<Unknown> &unknowns,
          const FitOptions &options = FitOptions()) const;

  /// Finds values of adjustable parameters and inputs that make a measure of a
  /// run as small or as large as possible while limits hold. The runs begin like
  /// this one, with its options, functions and present values.
  Optimum optimise(const DesignProblem &problem,
                   const OptimiseOptions &options = OptimiseOptions()) const;

  /// The object of the C interface.
  rustscape_simulation *native() const noexcept { return handle_.get(); }

 private:
  friend class CompiledModel;
  friend class Netlist;
  friend struct OperatingPoint;
  friend struct detail::SampleCaller;
  using Handle = detail::Handle<rustscape_simulation, rustscape_simulation_release>;
  using PointHandle = detail::Handle<rustscape_point, rustscape_point_release>;

  Simulation() = default;
  explicit Simulation(Handle handle) : handle_(std::move(handle)) {}
  static OperatingPoint point(Handle rest, const PointHandle &report);
  static std::int32_t compute(void *user, rustscape_simulation *run, double *outputs,
                              std::size_t count) noexcept;

  Handle handle_;
};

/// A static solution of a model.
struct OperatingPoint {
  /// A run that stands at the point. It can be continued or linearised.
  Simulation simulation;
  /// Whether every equation is satisfied.
  bool satisfied = false;
  std::vector<EquationCheck> equations;
  /// The states with their rates of change for each second.
  std::vector<Quantity> rates;
};

inline OperatingPoint Simulation::point(Handle rest, const PointHandle &report) {
  OperatingPoint point{Simulation(std::move(rest)), false, {}, {}};
  std::int32_t satisfied = 0;
  detail::check(rustscape_point_is_satisfied(report.get(), &satisfied));
  point.satisfied = satisfied != 0;
  std::size_t count = 0;
  detail::check(rustscape_point_equation_count(report.get(), &count));
  for (std::size_t index = 0; index < count; ++index) {
    auto own = detail::sized<rustscape_equation>();
    detail::check(rustscape_point_equation(report.get(), index, &own));
    point.equations.push_back(
        {own.component, own.text, own.satisfied != 0, own.error, own.relative_error});
  }
  detail::check(rustscape_point_rate_count(report.get(), &count));
  for (std::size_t index = 0; index < count; ++index) {
    auto own = detail::sized<rustscape_quantity>();
    detail::check(rustscape_point_rate(report.get(), index, &own));
    point.rates.push_back({own.name, own.unit, own.value});
  }
  return point;
}

inline OperatingPoint Simulation::operating_point() const {
  Handle rest;
  PointHandle report;
  detail::check(rustscape_simulation_operating_point(native(), rest.out(), report.out()));
  return point(std::move(rest), report);
}

inline OperatingPoint Simulation::operating_point_for(Analysis analysis) const {
  Handle rest;
  PointHandle report;
  detail::check(rustscape_simulation_operating_point_for(
      native(), static_cast<std::int32_t>(analysis), rest.out(), report.out()));
  return point(std::move(rest), report);
}

inline OperatingPoint Simulation::trim(const Trim &request) const {
  const detail::Texts names(request.fixed, [](const auto &own) -> const std::string & {
    return own.first;
  });
  std::vector<double> values;
  for (const auto &own : request.fixed) {
    values.push_back(own.second);
  }
  const detail::Texts moving(request.moving);
  const detail::Unknowns free(request.free);
  rustscape_trim_request own{};
  detail::check(rustscape_trim_request_init(&own, sizeof own));
  own.fixed_names = names.data();
  own.fixed_values = values.data();
  own.fixed_count = names.size();
  own.moving = moving.data();
  own.moving_count = moving.size();
  own.free = free.get();
  Handle rest;
  PointHandle report;
  detail::check(rustscape_simulation_trim(native(), &own, rest.out(), report.out()));
  return point(std::move(rest), report);
}

namespace detail {

/// A progress function with the exception that it threw.
struct Watcher {
  const std::function<void(std::size_t, std::size_t)> *function;
  std::exception_ptr thrown;
};

extern "C" {
inline std::int32_t rustscape_hpp_progress(void *user, std::size_t finished, std::size_t count) {
  auto *watcher = static_cast<Watcher *>(user);
  if (watcher->thrown != nullptr) {
    return 1;
  }
  try {
    (*watcher->function)(finished, count);
    return 0;
  } catch (...) {
    // The library calls this from one thread at a time.
    watcher->thrown = std::current_exception();
    return 1;
  }
}
}

/// The options of a study for the library.
class Study {
 public:
  explicit Study(const SweepOptions &options) : watcher_{&options.progress, nullptr} {
    check(rustscape_sweep_options_init(&own_, sizeof own_));
    own_.threads = options.threads;
    own_.keep = options.keep ? 1 : 0;
    if (options.canceller != nullptr) {
      own_.canceller = options.canceller->native();
      if (own_.canceller == nullptr) {
        throw simple_error("invalid-argument", "the canceller was moved away");
      }
    }
    if (options.progress) {
      own_.progress = rustscape_hpp_progress;
      own_.user = &watcher_;
    }
  }
  Study(const Study &) = delete;
  Study &operator=(const Study &) = delete;

  const rustscape_sweep_options *get() const noexcept { return &own_; }
  /// Where the library puts the samples.
  rustscape_samples **out() noexcept { return handle_.out(); }

  /// Throws the exception of the progress function, if there was one.
  void rethrow() const {
    if (watcher_.thrown != nullptr) {
      std::rethrow_exception(watcher_.thrown);
    }
  }

  /// The samples, or the exception of the progress function.
  std::vector<Sample> samples() const {
    rethrow();
    std::size_t count = 0;
    check(rustscape_samples_count(handle_.get(), &count));
    std::vector<Sample> list;
    list.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
      list.push_back(sample(index));
    }
    return list;
  }

 private:
  Sample sample(std::size_t index) const {
    auto found = sized<rustscape_sample>();
    check(rustscape_samples_get(handle_.get(), index, &found));
    Sample sample;
    sample.outcome = static_cast<SampleOutcome>(found.outcome);
    const Numbers tried(found.values, found.value_count);
    const Numbers ends(found.outputs, found.output_count);
    sample.values.assign(tried.begin(), tried.end());
    sample.outputs.assign(ends.begin(), ends.end());
    ResultsHandle results;
    check(rustscape_samples_results(handle_.get(), index, results.out()));
    if (results) {
      sample.results.emplace(std::move(results));
    }
    ErrorHandle error;
    check(rustscape_samples_error(handle_.get(), index, error.out()));
    if (error) {
      Failure failure = read(error);
      sample.error = std::move(failure.error);
      sample.original = std::move(failure.original);
    }
    return sample;
  }

  Watcher watcher_;
  rustscape_sweep_options own_{};
  Handle<rustscape_samples, rustscape_samples_release> handle_;
};

/// Reads the sources of noise, and the numbers of all of them as a matrix.
using NoiseHandle = Handle<rustscape_noise, rustscape_noise_release>;
inline std::pair<std::vector<NoiseSource>, Matrix> read(const NoiseHandle &handle) {
  std::size_t count = 0;
  check(rustscape_noise_source_count(handle.get(), &count));
  std::vector<NoiseSource> sources;
  Matrix values{count, 0, {}};
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_noise_source>();
    check(rustscape_noise_get_source(handle.get(), index, &own));
    sources.push_back({own.component, own.label});
    const Numbers row(own.values, own.value_count);
    values.columns = row.size();
    values.values.insert(values.values.end(), row.begin(), row.end());
  }
  return {std::move(sources), std::move(values)};
}

/// Copies a list of numbers that belongs to an object.
template <typename T>
std::vector<double> numbers(rustscape_status (*function)(const T *, const double **, std::size_t *),
                            const T *object) {
  const double *values = nullptr;
  std::size_t count = 0;
  check(function(object, &values, &count));
  const Numbers own(values, count);
  return {own.begin(), own.end()};
}

}  // namespace detail

inline std::vector<Sample> Simulation::sweep(const Design &design,
                                             const std::vector<std::string> &outputs,
                                             const SweepOptions &options) const {
  const detail::Texts names(outputs);
  detail::Study study(options);
  detail::check(rustscape_simulation_sweep(native(), design.native(), names.data(), names.size(),
                                           study.get(), study.out()));
  return study.samples();
}

inline std::int32_t Simulation::compute(void *user, rustscape_simulation *run, double *outputs,
                                        std::size_t count) noexcept {
  using Function = std::function<std::vector<double>(Simulation &)>;
  Simulation simulation;
  *simulation.handle_.out() = run;
  std::int32_t status = 0;
  try {
    const std::vector<double> found = (*static_cast<const Function *>(user))(simulation);
    if (found.size() != count) {
      throw detail::simple_error("invalid-argument",
                                 "the function returned " + std::to_string(found.size()) +
                                     " numbers instead of " + std::to_string(count));
    }
    for (std::size_t index = 0; index < count; ++index) {
      outputs[index] = found[index];
    }
  } catch (...) {
    status = detail::pass_exception();
  }
  // The run belongs to the library.
  static_cast<void>(simulation.handle_.detach());
  return status;
}

namespace detail {

/// Knows the private parts of a simulation.
struct SampleCaller {
  static std::int32_t call(void *user, rustscape_simulation *run, double *outputs,
                           std::size_t count) noexcept {
    return Simulation::compute(user, run, outputs, count);
  }
};

extern "C" {
inline std::int32_t rustscape_hpp_sample(void *user, rustscape_simulation *run, double *outputs,
                                         std::size_t count) {
  return SampleCaller::call(user, run, outputs, count);
}
}

}  // namespace detail

inline std::vector<Sample> Simulation::sweep_with(
    const Design &design, std::size_t count,
    const std::function<std::vector<double>(Simulation &)> &function,
    const SweepOptions &options) const {
  if (!function) {
    throw detail::simple_error("invalid-argument", "the function is empty");
  }
  // The library hands the pointer back as it is, and nothing changes the function.
  auto *user = const_cast<std::function<std::vector<double>(Simulation &)> *>(&function);
  detail::Study study(options);
  detail::check(rustscape_simulation_sweep_with(native(), design.native(),
                                                detail::rustscape_hpp_sample, user, count,
                                                study.get(), study.out()));
  return study.samples();
}

inline NoiseSpectrum Simulation::noise(const std::string &output, const std::string &input,
                                       std::vector<double> frequencies) const {
  detail::NoiseHandle handle;
  detail::check(rustscape_simulation_noise(native(), detail::text(output),
                                           detail::text_or_null(input), frequencies.data(),
                                           frequencies.size(), handle.out()));
  const rustscape_noise *own = handle.get();
  std::vector<Channel> channels = detail::ask(rustscape_noise_channels, own);
  NoiseSpectrum found;
  found.output = std::move(channels.at(0));
  if (channels.size() > 1) {
    found.input = std::move(channels[1]);
    found.input_density = detail::numbers(rustscape_noise_input_density, own);
  }
  found.density = detail::numbers(rustscape_noise_density, own);
  std::tie(found.sources, found.contributions) = detail::read(handle);
  found.contributions.columns = frequencies.size();
  found.frequencies = std::move(frequencies);
  return found;
}

inline NoiseTotal Simulation::noise_total(const std::string &output, double lowest,
                                          double highest) const {
  detail::NoiseHandle handle;
  NoiseTotal found;
  detail::check(rustscape_simulation_noise_total(native(), detail::text(output), lowest, highest,
                                                 &found.rms, handle.out()));
  found.band = {lowest, highest};
  found.output = std::move(detail::ask(rustscape_noise_channels, static_cast<const rustscape_noise *>(handle.get())).at(0));
  found.power = detail::numbers(rustscape_noise_density, static_cast<const rustscape_noise *>(handle.get())).at(0);
  Matrix powers;
  std::tie(found.sources, powers) = detail::read(handle);
  found.powers = std::move(powers.values);
  return found;
}

inline FrequencyResponse Simulation::stimulated(const std::string &output,
                                                const std::string &analysis,
                                                std::vector<double> frequencies) const {
  const std::size_t count = frequencies.size();
  const std::vector<double> room(count);
  FrequencyResponse found{std::move(frequencies), room, room, room, room};
  detail::check(rustscape_simulation_stimulated(
      native(), detail::text(output), detail::text(analysis), found.frequencies.data(), count,
      found.real.data(), found.imaginary.data(), found.gain_db.data(), found.phase.data()));
  return found;
}

inline Sensitivities Simulation::sensitivities(const std::vector<std::string> &outputs,
                                               const std::vector<std::string> &parameters,
                                               std::vector<double> times) const {
  const detail::Texts of(outputs);
  const detail::Texts by(parameters);
  detail::Handle<rustscape_sensitivities, rustscape_sensitivities_release> handle;
  detail::check(rustscape_simulation_sensitivities(native(), of.data(), of.size(), by.data(),
                                                   by.size(), times.data(), times.size(),
                                                   handle.out()));
  const rustscape_sensitivities *own = handle.get();
  Sensitivities found;
  found.outputs = detail::ask(rustscape_sensitivities_outputs, own);
  found.parameters = detail::ask(rustscape_sensitivities_parameters, own);
  found.warnings = detail::ask(rustscape_sensitivities_warnings, own);
  auto matrix = detail::sized<rustscape_matrix>();
  detail::check(rustscape_sensitivities_values(own, &matrix));
  found.values = detail::read(matrix);
  for (std::size_t index = 0; index < times.size(); ++index) {
    detail::check(rustscape_sensitivities_slopes(own, index, &matrix));
    found.slopes.push_back(detail::read(matrix));
  }
  found.times = std::move(times);
  return found;
}

/// Finds the parameters with which several simulations agree best with what was
/// measured in each. A parameter has the same value in all of them.
inline Fit fit(
    const std::vector<std::pair<const Simulation *, std::vector<Measurement>>> &trials,
    const std::vector<Unknown> &unknowns, const FitOptions &options = FitOptions()) {
  struct Lists {
    std::vector<double> times;
    std::vector<double> values;
  };
  std::vector<Lists> lists;
  std::vector<rustscape_measurement> given;
  std::vector<std::pair<std::size_t, std::size_t>> positions;
  for (std::size_t trial = 0; trial < trials.size(); ++trial) {
    const auto &[simulation, measurements] = trials[trial];
    for (std::size_t index = 0; index < measurements.size(); ++index) {
      const Measurement &own = measurements[index];
      Lists list;
      for (const auto &[time, value] : own.points) {
        list.times.push_back(time);
        list.values.push_back(value);
      }
      given.push_back({simulation == nullptr ? nullptr : simulation->native(),
                       detail::text(own.output), list.times.data(), list.values.data(),
                       own.points.size(), detail::chosen(own.deviation)});
      // Moving a vector keeps its numbers where they are.
      lists.push_back(std::move(list));
      positions.emplace_back(trial, index);
    }
  }
  const detail::Unknowns wanted(unknowns);
  rustscape_fit_options choices{};
  detail::check(rustscape_fit_options_init(&choices, sizeof choices));
  choices.evaluations = options.evaluations;
  choices.tolerance = options.tolerance;
  choices.confidence = options.confidence;
  detail::Handle<rustscape_fit, rustscape_fit_release> handle;
  detail::check(
      rustscape_fit_run(given.data(), given.size(), wanted.get(), &choices, handle.out()));

  const rustscape_fit *own = handle.get();
  Fit found;
  auto outcome = detail::sized<rustscape_fit_outcome>();
  detail::check(rustscape_fit_get(own, &outcome));
  found.sum_of_squares = outcome.sum_of_squares;
  found.evaluations = outcome.evaluations;
  found.converged = outcome.converged != 0;
  auto matrix = detail::sized<rustscape_matrix>();
  detail::check(rustscape_fit_covariance(own, &matrix));
  found.covariance = detail::read(matrix);
  found.warnings = detail::ask(rustscape_fit_warnings, own);
  std::size_t count = 0;
  detail::check(rustscape_fit_parameter_count(own, &count));
  for (std::size_t index = 0; index < count; ++index) {
    auto entry = detail::sized<rustscape_estimate>();
    detail::check(rustscape_fit_parameter(own, index, &entry));
    Estimate estimate;
    estimate.name = entry.name;
    estimate.unit = entry.unit;
    estimate.value = entry.value;
    estimate.is_at_bound = entry.is_at_bound != 0;
    if (entry.deviation == entry.deviation) {
      estimate.deviation = entry.deviation;
    }
    if (entry.lower == entry.lower && entry.upper == entry.upper) {
      estimate.interval = {entry.lower, entry.upper};
    }
    found.parameters.push_back(std::move(estimate));
  }
  detail::check(rustscape_fit_residual_count(own, &count));
  for (std::size_t index = 0; index < count; ++index) {
    auto entry = detail::sized<rustscape_residual>();
    detail::check(rustscape_fit_residual(own, index, &entry));
    const auto &[trial, measurement] = positions.at(entry.measurement);
    found.residuals.push_back({trial, measurement, entry.time, entry.measured, entry.computed});
  }
  return found;
}

inline Fit Simulation::fit(const std::vector<Measurement> &measurements,
                           const std::vector<Unknown> &unknowns, const FitOptions &options) const {
  return rustscape::fit({{this, measurements}}, unknowns, options);
}

namespace detail {

/// Something that is NaN if it is missing.
inline std::optional<double> known(double value) noexcept {
  // Only numbers that are not NaN equal themselves.
  return value == value ? std::optional<double>(value) : std::nullopt;
}

inline std::vector<Reading> readings(const double *values, const double *times,
                                     std::size_t count) {
  std::vector<Reading> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    list.push_back({known(values[index]), known(times[index])});
  }
  return list;
}

extern "C" {
inline std::int32_t rustscape_hpp_search(void *user, const rustscape_search_progress *progress) {
  try {
    const Numbers design(progress->design, progress->design_count);
    SearchProgress own;
    own.runs = progress->runs;
    own.failed = progress->failed;
    own.goal = known(progress->goal);
    own.kept = progress->kept != 0;
    own.design.assign(design.begin(), design.end());
    (*static_cast<const std::function<void(const SearchProgress &)> *>(user))(own);
    return 0;
  } catch (...) {
    return pass_exception();
  }
}
}

/// The options and the answer of a search. The original must stay alive.
class Search {
 public:
  explicit Search(const OptimiseOptions &options) : progress_(options.progress) {
    check(rustscape_optimise_options_init(&own_, sizeof own_));
    own_.starts = options.starts;
    own_.seed = options.seed;
    own_.runs = options.runs;
    own_.combinations = options.combinations;
    own_.points = options.points;
    own_.tolerance = options.tolerance;
    own_.threads = options.threads;
    if (options.canceller != nullptr) {
      own_.canceller = options.canceller->native();
      if (own_.canceller == nullptr) {
        throw simple_error("invalid-argument", "the canceller was moved away");
      }
    }
    if (progress_) {
      own_.progress = rustscape_hpp_search;
      own_.user = &progress_;
    }
  }
  Search(const Search &) = delete;
  Search &operator=(const Search &) = delete;

  const rustscape_optimise_options *get() const noexcept { return &own_; }
  /// Where the library puts the answer.
  rustscape_optimum **out() noexcept { return handle_.out(); }

  Optimum answer() const {
    auto summary = sized<rustscape_optimum_summary>();
    check(rustscape_optimum_get(handle_.get(), &summary));
    Optimum found;
    for (std::size_t index = 0; index < summary.design_count; ++index) {
      found.designs.push_back(design(index, summary));
    }
    for (std::size_t index = 0; index < summary.conflict_count; ++index) {
      found.conflict.push_back(summary.conflict[index]);
    }
    found.ending = static_cast<Ending>(summary.ending);
    found.coverage = static_cast<Coverage>(summary.coverage);
    found.combinations = summary.combinations;
    found.starts = summary.starts;
    found.reached = summary.reached;
    found.runs = summary.runs;
    found.failed = summary.failed;
    for (std::size_t index = 0; index < summary.failure_count; ++index) {
      auto own = sized<rustscape_failed_design>();
      MessagesHandle messages;
      check(rustscape_optimum_failure(handle_.get(), index, &own, messages.out()));
      const Numbers values(own.values, own.value_count);
      found.failures.push_back({{values.begin(), values.end()}, own.case_index, read(messages)});
    }
    MessagesHandle notes;
    check(rustscape_optimum_notes(handle_.get(), notes.out()));
    found.notes = read(notes);
    const char *text = nullptr;
    check(rustscape_optimum_text(handle_.get(), &text));
    found.text = text;
    return found;
  }

 private:
  FoundDesign design(std::size_t position, const rustscape_optimum_summary &summary) const {
    FoundDesign found;
    std::int32_t kept = 0;
    check(rustscape_optimum_is_kept(handle_.get(), position, &kept));
    found.kept = kept != 0;
    for (std::size_t index = 0; index < summary.parameter_count; ++index) {
      found.parameters.push_back(parameter(position, index));
    }
    for (std::size_t index = 0; index < summary.goal_count; ++index) {
      auto own = sized<rustscape_design_goal>();
      check(rustscape_optimum_goal(handle_.get(), position, index, &own));
      FoundGoal goal;
      goal.value = known(own.value);
      if (own.case_index >= 0) {
        goal.in_case = static_cast<std::size_t>(own.case_index);
      }
      goal.readings = readings(own.values, own.times, own.case_count);
      found.goals.push_back(std::move(goal));
    }
    for (std::size_t index = 0; index < summary.limit_count; ++index) {
      auto own = sized<rustscape_design_limit>();
      check(rustscape_optimum_limit(handle_.get(), position, index, &own));
      FoundLimit limit;
      limit.text = own.text;
      limit.readings = readings(own.values, own.times, own.case_count);
      limit.kept = own.kept != 0;
      limit.in_case = own.case_index;
      limit.margin = known(own.margin);
      limit.decides = own.decides != 0;
      limit.price = known(own.price);
      found.limits.push_back(std::move(limit));
    }
    return found;
  }

  FoundParameter parameter(std::size_t position, std::size_t index) const {
    auto own = sized<rustscape_design_parameter>();
    check(rustscape_optimum_parameter(handle_.get(), position, index, &own));
    FoundParameter found;
    found.name = own.name;
    found.unit = own.unit;
    found.value = own.value;
    found.part = optional_text(own.part);
    if (own.range_end != 0) {
      found.at = static_cast<RangeEnd>(own.range_end);
    }
    const Numbers slopes(own.slopes, own.slope_count);
    found.slopes.assign(slopes.begin(), slopes.end());
    for (std::size_t number = 0; number < own.neighbour_count; ++number) {
      auto other = sized<rustscape_design_neighbour>();
      check(rustscape_optimum_neighbour(handle_.get(), position, index, number, &other));
      const Numbers goals(other.goals, other.goal_count);
      found.neighbours.push_back({other.value,
                                  optional_text(other.part),
                                  {goals.begin(), goals.end()},
                                  other.kept != 0});
    }
    return found;
  }

  std::function<void(const SearchProgress &)> progress_;
  rustscape_optimise_options own_{};
  Handle<rustscape_optimum, rustscape_optimum_release> handle_;
};

}  // namespace detail

inline Optimum Simulation::optimise(const DesignProblem &problem,
                                    const OptimiseOptions &options) const {
  detail::Search search(options);
  detail::check(
      rustscape_simulation_optimise(native(), problem.native(), search.get(), search.out()));
  return search.answer();
}

/// A question about a design whose models may have to be built for it.
struct DesignStudy {
  /// The component. An empty name stands for the only one.
  std::string component;
  /// Values of other parameters, such as `{"R", "4.7 kOhm"}`.
  std::vector<std::pair<std::string, std::string>> overrides;
  CompileOptions compile;
  Options run;
  OptimiseOptions search;
};

/// A function that the equations of a model call.
struct Signature {
  std::string name;
  /// The SI units of its arguments.
  std::vector<std::string> arguments;
  /// The SI unit of its result.
  std::string result;
};

/// A model that is prepared for running. It never changes, and any number of
/// threads can use it.
class CompiledModel {
 public:
  std::string name() const {
    const char *name = nullptr;
    detail::check(rustscape_compiled_name(native(), &name));
    return name;
  }
  /// The inputs, which a run or a function supplies.
  std::vector<Channel> inputs() const { return detail::ask(rustscape_compiled_inputs, native()); }
  /// The parameters that can change without compiling again.
  std::vector<Channel> parameters() const {
    return detail::ask(rustscape_compiled_parameters, native());
  }
  /// Everything that a run computes, also derivatives such as `der(x)`.
  std::vector<Channel> variables() const {
    return detail::ask(rustscape_compiled_variables, native());
  }

  /// The functions that the program must supply.
  std::vector<Signature> functions() const {
    detail::SignaturesHandle handle;
    detail::check(rustscape_compiled_functions(native(), handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_signatures_count(handle.get(), &count));
    std::vector<Signature> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_signature>();
      detail::check(rustscape_signatures_get(handle.get(), index, &own));
      Signature signature{own.name, {}, own.result};
      for (std::size_t position = 0; position < own.argument_count; ++position) {
        const char *unit = nullptr;
        detail::check(rustscape_signatures_argument(handle.get(), index, position, &unit));
        signature.arguments.emplace_back(unit);
      }
      list.push_back(std::move(signature));
    }
    return list;
  }

  /// Looks for mistakes that show only when the equations are solved. Returns
  /// warnings.
  std::vector<Message> check() const { return detail::ask(rustscape_compiled_check, native()); }

  /// Converts a value of something in the model from a unit to SI units.
  double to_si(const std::string &name, double value, const std::string &unit) const {
    double result = 0.0;
    detail::check(rustscape_compiled_to_si(native(), detail::text(name), value,
                                           detail::text(unit), &result));
    return result;
  }
  /// The opposite.
  double from_si(const std::string &name, double value, const std::string &unit) const {
    double result = 0.0;
    detail::check(rustscape_compiled_from_si(native(), detail::text(name), value,
                                             detail::text(unit), &result));
    return result;
  }

  /// Prepares a run. Nothing is computed until it starts.
  Simulation simulate(const Options &options = Options()) const {
    Simulation simulation;
    detail::check(rustscape_compiled_simulate(native(), detail::RunChoices(options).get(),
                                              simulation.handle_.out()));
    return simulation;
  }

  const rustscape_compiled *native() const noexcept { return handle_.get(); }

 private:
  friend class Model;
  friend class MixedModel;
  CompiledModel() = default;
  detail::Handle<rustscape_compiled, rustscape_compiled_release> handle_;
};

/// How to export a model as a simulation unit.
struct ExportOptions {
  /// `cs` for Co-Simulation, `me` for Model Exchange, `both`, or `auto` for all
  /// that the model allows.
  std::string kinds = "auto";
  /// The name of the libraries in the unit. An empty one is made from that of the
  /// model.
  std::string name;
  /// Variables that are outputs, besides the declared ones.
  std::vector<std::string> outputs;
  /// Which parameters are tunable, and what is known about rates of inputs.
  CompileOptions compile;
  /// The usual length of a run, and the settings of the solver for
  /// Co-Simulation.
  Options run;
  /// Runtime libraries for the platforms on which the unit shall run. Without
  /// any, it is the one beside this program.
  std::vector<std::string> runtimes;
};

/// How to use a simulation unit.
struct UnitOptions {
  /// `me` for Model Exchange, `cs` for Co-Simulation, or `auto` for Model
  /// Exchange if the unit has it.
  std::string kind = "auto";
  /// Seconds between two communication points of Co-Simulation.
  std::optional<double> step;
  /// The relative tolerance for a solver in the unit.
  std::optional<double> tolerance;
  /// Other variables of the unit that shall be outputs too.
  std::vector<std::string> outputs;
  /// Runs the unit in a process of its own, so that a crash of the unit is only
  /// an error of the run.
  bool isolate = false;
  /// The program `rustscape` that hosts an isolated unit. An empty name stands
  /// for the one beside this program or in the search path of the system.
  std::string host;
  /// How long an isolated unit may take for one answer in seconds. Without it,
  /// this is a minute.
  std::optional<double> time_limit;
};

/// The largest error of a coupler during a run in pieces, in SI units.
struct CouplerError {
  std::string name;
  double error = 0.0;
  /// The largest value of the same kind at its ends.
  double largest = 0.0;
};

/// A complete run of a model in pieces.
struct SplitRun {
  Results results;
  std::vector<CouplerError> couplers;
  /// Problems that did not prevent the run, beside those of the model.
  std::vector<Message> warnings;
  /// A text for people about the pieces and the errors.
  std::string text;
};

/// A component that a coupler could replace.
struct SplitPlace {
  std::string component;
  std::string coupler;
  /// A delay in seconds with which the error should be about one percent.
  double delay_time = 0.0;
  double error = 0.0;
  double largest = 0.0;
  /// How many times faster the run would be with this coupler alone.
  double gain = 0.0;
  /// Whether it is one of those that should be replaced together.
  bool together = false;
};

/// Places where a model could be split.
struct SplitPlaces {
  std::vector<SplitPlace> places;
  /// A text for people. If nothing is to be gained, it says why.
  std::string text;
};

class DigitalModel;
class MixedModel;
class Link;

/// A component with everything it contains.
class Model {
 public:
  std::string name() const {
    const char *name = nullptr;
    detail::check(rustscape_model_name(native(), &name));
    return name;
  }
  /// What is probably wrong but does not prevent using the model.
  std::vector<Message> warnings() const { return detail::ask(rustscape_model_warnings, native()); }
  /// All parameters.
  std::vector<Channel> parameters() const {
    return detail::ask(rustscape_model_parameters, native());
  }

  /// The faults that its parts state. Any wire can open and any two nodes can
  /// touch besides.
  std::vector<Fault> stated_faults() const {
    detail::Handle<rustscape_faults, rustscape_faults_release> handle;
    detail::check(rustscape_model_faults(native(), handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_faults_count(handle.get(), &count));
    std::vector<Fault> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_fault>();
      detail::check(rustscape_faults_get(handle.get(), index, &own));
      Fault fault{own.name, own.description, own.grows != 0, {}};
      for (std::size_t position = 0; position < own.parameter_count; ++position) {
        const char *name = nullptr;
        const char *value = nullptr;
        const char *text = nullptr;
        detail::check(
            rustscape_faults_parameter(handle.get(), index, position, &name, &value, &text));
        fault.parameters.push_back({name, value, text});
      }
      list.push_back(std::move(fault));
    }
    return list;
  }

  /// Prepares the model for running.
  CompiledModel compile(const CompileOptions &options = CompileOptions()) const {
    CompiledModel compiled;
    detail::check(rustscape_model_compile(native(), detail::CompileChoices(options).get(),
                                          compiled.handle_.out()));
    return compiled;
  }

  /// Splits the model at the couplers in it and runs it in pieces with steps of their
  /// own. The options need an `interval`.
  SplitRun run_split(const Options &options,
                     const CompileOptions &compiling = CompileOptions()) const {
    detail::Handle<rustscape_split, rustscape_split_release> handle;
    detail::check(rustscape_model_run_split(native(), detail::CompileChoices(compiling).get(),
                                            detail::RunChoices(options).get(), handle.out()));
    detail::ResultsHandle results;
    detail::check(rustscape_split_results(handle.get(), results.out()));
    const char *text = nullptr;
    detail::check(rustscape_split_text(handle.get(), &text));
    SplitRun run{
        Results(std::move(results)),
        {},
        detail::ask<rustscape_messages, rustscape_split>(rustscape_split_warnings, handle.get()),
        text};
    std::size_t count = 0;
    detail::check(rustscape_split_count(handle.get(), &count));
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_coupler>();
      detail::check(rustscape_split_get(handle.get(), index, &own));
      run.couplers.push_back({own.name, own.error, own.largest});
    }
    return run;
  }

  /// Runs the model once in one piece and proposes components that a coupler could
  /// replace, with the gain and the error to expect. Splits nothing.
  SplitPlaces places_to_split(const Options &options,
                              const CompileOptions &compiling = CompileOptions()) const {
    detail::Handle<rustscape_split_places, rustscape_split_places_release> handle;
    detail::check(rustscape_model_places_to_split(native(),
                                                  detail::CompileChoices(compiling).get(),
                                                  detail::RunChoices(options).get(), handle.out()));
    const char *text = nullptr;
    detail::check(rustscape_split_places_text(handle.get(), &text));
    SplitPlaces found{{}, text};
    std::size_t count = 0;
    detail::check(rustscape_split_places_count(handle.get(), &count));
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_split_place>();
      detail::check(rustscape_split_places_get(handle.get(), index, &own));
      found.places.push_back({own.component, own.coupler, own.delay_time, own.error, own.largest,
                              own.gain, own.together != 0});
    }
    return found;
  }

  /// Connects the model with a design in digital Verilog, unless it is null, and
  /// with pins, and compiles it.
  MixedModel coupled(const DigitalModel *digital, const std::vector<Link> &links,
                     const CompileOptions &options = CompileOptions()) const;

  /// Writes the model as a unit of FMI 3.0, which other tools can run, to a file
  /// that should end in `.fmu`. Returns what the user should know.
  std::vector<Message> export_unit(const std::string &path,
                                   const ExportOptions &options = ExportOptions()) const {
    const detail::Texts outputs(options.outputs);
    const detail::Texts runtimes(options.runtimes);
    rustscape_export_options own{};
    detail::check(rustscape_export_options_init(&own, sizeof own));
    own.kinds = detail::text(options.kinds);
    own.name = detail::text_or_null(options.name);
    own.outputs = outputs.data();
    own.output_count = outputs.size();
    own.runtimes = runtimes.data();
    own.runtime_count = runtimes.size();
    detail::MessagesHandle notes;
    detail::check(rustscape_model_export_unit(
        native(), detail::text(path), &own, detail::CompileChoices(options.compile).get(),
        detail::RunChoices(options.run).get(), notes.out()));
    return detail::read(notes);
  }

  const rustscape_model *native() const noexcept { return handle_.get(); }

 private:
  friend class Project;
  friend class Netlist;
  Model() = default;
  detail::Handle<rustscape_model, rustscape_model_release> handle_;
};

/// How a design in digital Verilog runs and what to record.
struct DigitalOptions {
  /// Where a complete run ends, or nothing to go on until `$finish` or until
  /// nothing happens any more. Many designs do neither.
  std::optional<double> stop = std::nullopt;
  /// Patterns of nets and variables to record, such as `top.**`. If this and
  /// `without` are empty, the design decides with `$dumpvars`.
  std::vector<std::string> record;
  std::vector<std::string> without;
};

/// A net, a variable or a named event.
struct DigitalSignal {
  /// The path, such as `top.counter.q`.
  std::string name;
  /// The word that declares it, such as `wire` or `reg`.
  std::string kind;
  /// The number of bits, or 0 for real numbers and events.
  std::uint32_t width = 0;
  bool is_signed = false;
  /// The first and the last index of a vector.
  std::optional<std::pair<std::int64_t, std::int64_t>> range;
  /// The first and the last index of an array.
  std::optional<std::pair<std::int64_t, std::int64_t>> elements;
};

/// Every recorded change of a net or variable, with the first value.
struct Trace {
  std::vector<double> times;
  /// The value from each time on. It is not a number if some bits are unknown.
  std::vector<double> values;
  /// The bits, the highest one first. Real numbers have none.
  std::vector<std::string> bits;
};

namespace detail {

using SignalsHandle = Handle<rustscape_digital_signals, rustscape_digital_signals_release>;
using TraceHandle = Handle<rustscape_trace, rustscape_trace_release>;

inline std::vector<DigitalSignal> read(const SignalsHandle &handle) {
  std::size_t count = 0;
  check(rustscape_digital_signals_count(handle.get(), &count));
  std::vector<DigitalSignal> list;
  list.reserve(count);
  for (std::size_t index = 0; index < count; ++index) {
    auto own = sized<rustscape_digital_signal>();
    check(rustscape_digital_signals_get(handle.get(), index, &own));
    DigitalSignal signal{own.name, own.kind, own.width, own.is_signed != 0, {}, {}};
    if (own.is_vector != 0) {
      signal.range = {own.first, own.last};
    }
    if (own.is_array != 0) {
      signal.elements = {own.first_element, own.last_element};
    }
    list.push_back(std::move(signal));
  }
  return list;
}

inline Trace read(const TraceHandle &handle) {
  const rustscape_trace *own = handle.get();
  Trace trace{numbers(rustscape_trace_times, own),
              numbers(rustscape_trace_values, own),
              {}};
  for (std::size_t index = 0; index < trace.times.size(); ++index) {
    const char *bits = nullptr;
    // Real numbers have no bits at all.
    if (rustscape_trace_bits(own, index, &bits) != RUSTSCAPE_STATUS_OK) {
      clear_last_error();
      break;
    }
    trace.bits.emplace_back(bits);
  }
  return trace;
}

}  // namespace detail

/// The state of a digital run at one moment.
class DigitalSnapshot {
 public:
  const rustscape_digital_snapshot *native() const noexcept { return handle_.get(); }

 private:
  friend class DigitalSimulation;
  DigitalSnapshot() = default;
  detail::Handle<rustscape_digital_snapshot, rustscape_digital_snapshot_release> handle_;
};

/// A run of a design in digital Verilog. Names are paths, and `top.memory[3]` is
/// an element of an array.
class DigitalSimulation {
 public:
  /// Every net, variable and named event.
  std::vector<DigitalSignal> signals() const {
    detail::SignalsHandle handle;
    detail::check(rustscape_digital_get_signals(native(), handle.out()));
    return detail::read(handle);
  }

  /// The shortest step of the design in seconds.
  double precision() const { return number(rustscape_digital_precision); }
  /// The present time in seconds.
  double time() const { return number(rustscape_digital_time); }
  /// When something happens next, or nothing if only a change from outside can
  /// cause anything.
  std::optional<double> next_time() const {
    const double time = number(rustscape_digital_next_time);
    return time == std::numeric_limits<double>::infinity() ? std::nullopt
                                                           : std::optional<double>(time);
  }

  /// Does everything up to a time, and at this time. If this throws, only
  /// restoring a snapshot helps; what was recorded can still be read.
  Progress advance_to(double time) {
    std::int32_t progress = 0;
    detail::check(rustscape_digital_advance_to(native(), time, &progress));
    return static_cast<Progress>(progress);
  }
  /// Advances by a time. A time of 0 does what follows from values that were set.
  Progress advance_by(double time) {
    std::int32_t progress = 0;
    detail::check(rustscape_digital_advance_by(native(), time, &progress));
    return static_cast<Progress>(progress);
  }
  /// Advances to the `stop` time of the options, or without one until `$finish`
  /// or until nothing happens any more.
  Progress run() {
    std::int32_t progress = 0;
    detail::check(rustscape_digital_run(native(), &progress));
    return static_cast<Progress>(progress);
  }

  /// The present value of a net, a variable or an element of an array. Throws
  /// with the code `unknown-value` if some bits are `x` or `z`.
  double value(const std::string &name) const {
    double value = 0.0;
    detail::check(rustscape_digital_value(native(), detail::text(name), &value));
    return value;
  }
  /// The present bits, the highest one first: `0`, `1`, `x` and `z`.
  std::string bits(const std::string &name) const {
    std::size_t length = 0;
    detail::check(rustscape_digital_bits(native(), detail::text(name), nullptr, 0, &length));
    // The place for the zero byte exists in every string.
    std::string bits(length, '\0');
    detail::check(
        rustscape_digital_bits(native(), detail::text(name), bits.data(), length + 1, nullptr));
    return bits;
  }

  /// Gives a net or variable a value from outside. A net gets one more driver,
  /// which stays until the next call or `undrive`.
  void set(const std::string &name, double value) {
    detail::check(rustscape_digital_set(native(), detail::text(name), value));
  }
  /// The same with one letter for each bit. A `z` does not drive a net.
  void set_bits(const std::string &name, const std::string &bits) {
    detail::check(rustscape_digital_set_bits(native(), detail::text(name), detail::text(bits)));
  }
  /// Ends what `set` drives a net with.
  void undrive(const std::string &name) {
    detail::check(rustscape_digital_undrive(native(), detail::text(name)));
  }

  /// Takes what the design has written since the start or the last call.
  std::vector<ModelMessage> take_messages() {
    detail::WrittenHandle handle;
    detail::check(rustscape_digital_take_messages(native(), handle.out()));
    return detail::read(handle);
  }

  /// Something that stops this run from another thread.
  Canceller canceller() const {
    detail::CancellerHandle handle;
    detail::check(rustscape_digital_canceller(native(), handle.out()));
    return Canceller(std::move(handle));
  }

  /// Saves the present state, with what was recorded until now.
  DigitalSnapshot snapshot() {
    DigitalSnapshot snapshot;
    detail::check(rustscape_digital_take_snapshot(native(), snapshot.handle_.out()));
    return snapshot;
  }
  /// Returns to a saved state, any number of times.
  void restore(const DigitalSnapshot &snapshot) {
    detail::check(rustscape_digital_restore(native(), snapshot.native()));
  }

  /// What was recorded of a net, a variable or an event so far.
  Trace trace(const std::string &name) const {
    detail::TraceHandle handle;
    detail::check(rustscape_digital_trace(native(), detail::text(name), handle.out()));
    return detail::read(handle);
  }
  /// Writes what was recorded so far to a file whose name ends in `.vcd` or
  /// `.fst`.
  void save(const std::string &path) const {
    detail::check(rustscape_digital_save(native(), detail::text(path)));
  }

  /// The object of the C interface.
  rustscape_digital *native() const noexcept { return handle_.get(); }

 private:
  friend class DigitalModel;
  DigitalSimulation() = default;

  double number(rustscape_status (*function)(const rustscape_digital *, double *)) const {
    double value = 0.0;
    detail::check(function(native(), &value));
    return value;
  }

  detail::Handle<rustscape_digital, rustscape_digital_release> handle_;
};

/// A design in digital Verilog with everything it contains.
class DigitalModel {
 public:
  /// What is probably wrong but does not prevent using the design.
  std::vector<Message> warnings() const {
    return detail::ask(rustscape_digital_model_warnings, native());
  }

  /// Prepares a run at the time zero.
  DigitalSimulation simulate(const DigitalOptions &options = DigitalOptions()) const {
    const detail::Texts record(options.record);
    const detail::Texts without(options.without);
    rustscape_digital_options own{};
    detail::check(rustscape_digital_options_init(&own, sizeof own));
    own.stop = detail::chosen(options.stop);
    own.record = record.data();
    own.record_count = record.size();
    own.without = without.data();
    own.without_count = without.size();
    DigitalSimulation run;
    detail::check(rustscape_digital_model_simulate(native(), &own, run.handle_.out()));
    return run;
  }

  const rustscape_digital_model *native() const noexcept { return handle_.get(); }

 private:
  friend class Project;
  friend class MixedModel;
  DigitalModel() = default;
  detail::Handle<rustscape_digital_model, rustscape_digital_model_release> handle_;
};

/// One end of a link between parts of a model, or of a pin.
class End {
 public:
  /// A pin, which `MixedSimulation::exchange` drives and reads.
  static End pin(std::string name) { return End("pin", std::move(name), 0.0, 0.0); }
  /// A net or variable of the digital part by its path, such as `top.pwm`.
  static End net(std::string path) { return End("net", std::move(path), 0.0, 0.0); }
  /// An input of the analog part that has one of two values, in SI units.
  static End levels(std::string input, double low, double high) {
    return End("levels", std::move(input), low, high);
  }
  /// A variable of the analog part that is a level: one above `rising`, and zero
  /// below `falling`, in SI units.
  static End threshold(std::string variable, double rising, double falling) {
    return End("threshold", std::move(variable), falling, rising);
  }
  static End threshold(std::string variable, double value) {
    return threshold(std::move(variable), value, value);
  }
  /// A number in SI units: an input that gets the value of a digital vector or
  /// real number, or a variable that the digital part reads.
  static End number(std::string name) { return End("number", std::move(name), 0.0, 0.0); }

 private:
  friend class Link;
  End(const char *kind, std::string name, double low, double high)
      : kind_(kind), name_(std::move(name)), low_(low), high_(high) {}

  rustscape_end native() const {
    auto own = detail::sized<rustscape_end>();
    own.kind = kind_;
    own.name = detail::text(name_);
    own.low = low_;
    own.high = high_;
    return own;
  }

  const char *kind_;
  std::string name_;
  double low_;
  double high_;
};

/// A connection through which one end gets what another has.
class Link {
 public:
  Link(End from, End to) : from_(std::move(from)), to_(std::move(to)) {}

  /// Adds it to a list of the C interface.
  void add_to(rustscape_links *links) const {
    const rustscape_end from = from_.native(), to = to_.native();
    detail::check(rustscape_links_add(links, &from, &to));
  }

 private:
  End from_;
  End to_;
};

namespace detail {

using LinksHandle = Handle<rustscape_links, rustscape_links_release>;

inline LinksHandle connect(const std::vector<Link> &links) {
  LinksHandle handle;
  check(rustscape_links_new(handle.out()));
  for (const Link &link : links) {
    link.add_to(handle.get());
  }
  return handle;
}

}  // namespace detail

/// How to build a program with a digital and an analog part.
struct MixedOptions {
  /// The name of the `connectrules` that insert converters. An empty one stands
  /// for the only ones.
  std::string rules;
  /// Gives each port of an instance its own converter.
  bool detailed = false;
  /// Connections that are not part of the program.
  std::vector<Link> links;
  CompileOptions compile;
};

/// A converter between nets of both parts.
struct Converter {
  /// Its path. Its nets and variables have names below it.
  std::string path;
  /// The `connectmodule`.
  std::string module;
  /// The rule that chose it, as it is written.
  std::string rule;
  /// `to-digital`, `to-analog` or `both`.
  std::string flow;
  /// The disciplines at its analog and at its digital side.
  std::string analog;
  std::string digital;
  /// The net in the upper module.
  std::string above;
  /// The nets at the ports below.
  std::vector<std::string> below;
  /// Its parameters with their values.
  std::vector<std::pair<std::string, std::string>> parameters;
};

/// A change of a pin.
struct Edge {
  /// In picoseconds since the beginning of the run.
  std::uint64_t time = 0;
  /// The position in `MixedModel::pins`.
  std::size_t pin = 0;
  bool level = false;
};

/// The state of a mixed run at one moment.
class MixedSnapshot {
 public:
  const rustscape_mixed_snapshot *native() const noexcept { return handle_.get(); }

 private:
  friend class MixedSimulation;
  MixedSnapshot() = default;
  detail::Handle<rustscape_mixed_snapshot, rustscape_mixed_snapshot_release> handle_;
};

/// A run of a model with a digital and an analog part.
class MixedSimulation {
 public:
  /// Finds the values at the start. Advancing does this too.
  void start() { detail::check(rustscape_mixed_start(native())); }
  /// Advances both parts to a time in seconds.
  Progress advance_to(double time) {
    std::int32_t progress = 0;
    detail::check(rustscape_mixed_advance_to(native(), time, &progress));
    return static_cast<Progress>(progress);
  }
  /// Advances by a time. A time of 0 does what follows from values that were set.
  Progress advance_by(double time) {
    std::int32_t progress = 0;
    detail::check(rustscape_mixed_advance_by(native(), time, &progress));
    return static_cast<Progress>(progress);
  }
  /// Advances to the `stop` time of the options.
  Progress run() {
    std::int32_t progress = 0;
    detail::check(rustscape_mixed_run(native(), &progress));
    return static_cast<Progress>(progress);
  }
  /// Lets everything happen that the analog part does at the end.
  void finish() { detail::check(rustscape_mixed_finish(native())); }
  /// The present time in seconds.
  double time() const {
    double time = 0.0;
    detail::check(rustscape_mixed_time(native(), &time));
    return time;
  }

  /// Advances to a time in picoseconds while the program changes pins at exact
  /// times. Returns how the other pins have changed since the last call. If the
  /// run pauses, finishes or is cancelled, `time` is earlier afterwards.
  std::vector<Edge> exchange(const std::vector<Edge> &edges, std::uint64_t until) {
    std::vector<rustscape_edge> given;
    given.reserve(edges.size());
    for (const Edge &edge : edges) {
      given.push_back({edge.time, edge.pin, edge.level ? 1 : 0});
    }
    detail::Handle<rustscape_edges, rustscape_edges_release> handle;
    detail::check(
        rustscape_mixed_exchange(native(), given.data(), given.size(), until, handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_edges_count(handle.get(), &count));
    std::vector<Edge> changed;
    changed.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
      rustscape_edge own{};
      detail::check(rustscape_edges_get(handle.get(), index, &own));
      changed.push_back({own.time, own.pin, own.level != 0});
    }
    return changed;
  }
  /// The present level of a pin by its position.
  bool level(std::size_t pin) const {
    std::int32_t level = 0;
    detail::check(rustscape_mixed_level(native(), pin, &level));
    return level != 0;
  }

  /// Sets an input or adjustable parameter of the analog part from now on.
  void set(const std::string &name, double value, const std::string &unit = {}) {
    detail::check(
        rustscape_mixed_set(native(), detail::text(name), value, detail::text_or_null(unit)));
  }
  /// Lets an input grow at a constant rate for each second.
  void set_ramp(const std::string &name, double value, double rate, const std::string &unit = {}) {
    detail::check(rustscape_mixed_set_ramp(native(), detail::text(name), value, rate,
                                           detail::text_or_null(unit)));
  }
  /// Lets a function supply an input, until the input is set again.
  void set_input_function(const std::string &name, InputFunction function) {
    const char *own_name = detail::text(name);
    function.give([&](const rustscape_input_function *own) {
      return rustscape_mixed_set_input_function(native(), own_name, own);
    });
  }
  void set_input_function(const std::string &name, std::function<double(double)> function) {
    set_input_function(name, InputFunction(std::move(function)));
  }
  /// Supplies a function that equations of the analog part call, in SI units.
  void set_function(const std::string &name, std::function<double(Numbers)> function) {
    const char *own_name = detail::text(name);
    if (!function) {
      throw detail::simple_error("invalid-argument", "the function is empty");
    }
    auto *user = new detail::EquationFunction(std::move(function));
    detail::check(rustscape_mixed_set_function(native(), own_name, detail::rustscape_hpp_equation,
                                               user, detail::rustscape_hpp_release_equation));
  }
  /// The present value of a variable, input or parameter of the analog part.
  double value(const std::string &name, const std::string &unit = {}) const {
    double value = 0.0;
    detail::check(rustscape_mixed_value(native(), detail::text(name), detail::text_or_null(unit),
                                        &value));
    return value;
  }

  /// Every net, variable and named event of the digital part.
  std::vector<DigitalSignal> signals() const {
    detail::SignalsHandle handle;
    detail::check(rustscape_mixed_get_signals(native(), handle.out()));
    return detail::read(handle);
  }
  /// The present value of a net or variable of the digital part. Throws with the
  /// code `unknown-value` if some bits are `x` or `z`.
  double digital_value(const std::string &name) const {
    double value = 0.0;
    detail::check(rustscape_mixed_digital_value(native(), detail::text(name), &value));
    return value;
  }
  /// The present bits, the highest one first: `0`, `1`, `x` and `z`.
  std::string digital_bits(const std::string &name) const {
    std::size_t length = 0;
    detail::check(rustscape_mixed_digital_bits(native(), detail::text(name), nullptr, 0, &length));
    std::string bits(length, '\0');
    detail::check(rustscape_mixed_digital_bits(native(), detail::text(name), bits.data(),
                                               length + 1, nullptr));
    return bits;
  }
  /// Gives a net or variable of the digital part a value from outside.
  void set_digital(const std::string &name, double value) {
    detail::check(rustscape_mixed_set_digital(native(), detail::text(name), value));
  }
  /// The same with one letter for each bit. A `z` does not drive a net.
  void set_digital_bits(const std::string &name, const std::string &bits) {
    detail::check(
        rustscape_mixed_set_digital_bits(native(), detail::text(name), detail::text(bits)));
  }
  /// Ends what `set_digital` drives a net with.
  void undrive_digital(const std::string &name) {
    detail::check(rustscape_mixed_undrive_digital(native(), detail::text(name)));
  }

  /// Records nets and variables of the digital part from now on, by patterns such
  /// as `top.**`. What was recorded before is lost.
  void record_digital(const std::vector<std::string> &record,
                      const std::vector<std::string> &without = {}) {
    const detail::Texts wanted(record);
    const detail::Texts unwanted(without);
    detail::check(rustscape_mixed_record_digital(native(), wanted.data(), wanted.size(),
                                                 unwanted.data(), unwanted.size()));
  }
  /// What was recorded of a net, a variable or an event of the digital part.
  Trace trace(const std::string &name) const {
    detail::TraceHandle handle;
    detail::check(rustscape_mixed_trace(native(), detail::text(name), handle.out()));
    return detail::read(handle);
  }
  /// Writes what was recorded of the digital part to a file whose name ends in
  /// `.vcd` or `.fst`.
  void save_digital(const std::string &path) const {
    detail::check(rustscape_mixed_save_digital(native(), detail::text(path)));
  }

  /// Writes a page that shows the mechanisms of the analog part in motion, like
  /// `Simulation::save_view`.
  void save_view(const std::string &path, const std::vector<std::string> &plots = {},
                 const std::optional<std::string> &title = std::nullopt) const {
    const detail::Texts patterns(plots);
    detail::check(rustscape_mixed_save_view(native(), detail::text(path), patterns.data(),
                                            patterns.size(),
                                            title ? detail::text(*title) : nullptr));
  }

  /// The results of the analog part so far.
  Results results() const {
    detail::ResultsHandle handle;
    detail::check(rustscape_mixed_results(native(), handle.out()));
    return Results(std::move(handle));
  }
  /// The energy accounts of the analog part, for a run with the option `energy`.
  Energy energy() const {
    detail::EnergyHandle handle;
    detail::check(rustscape_mixed_energy(native(), handle.out()));
    return detail::read(handle);
  }
  /// What the solver of the analog part did.
  Summary summary() const {
    detail::SummaryHandle handle;
    detail::check(rustscape_mixed_summary(native(), handle.out()));
    return detail::read(handle);
  }
  /// Problems that did not prevent the run, with those of the model.
  std::vector<Message> warnings() const {
    return detail::ask<rustscape_messages, rustscape_mixed>(rustscape_mixed_warnings, native());
  }
  /// Takes what both parts have written since the start or the last call.
  std::vector<ModelMessage> take_messages() {
    detail::WrittenHandle handle;
    detail::check(rustscape_mixed_take_messages(native(), handle.out()));
    return detail::read(handle);
  }

  /// Something that stops this run from another thread.
  Canceller canceller() const {
    detail::CancellerHandle handle;
    detail::check(rustscape_mixed_canceller(native(), handle.out()));
    return Canceller(std::move(handle));
  }
  /// Saves the present state, with what was recorded until now.
  MixedSnapshot snapshot() const {
    MixedSnapshot snapshot;
    detail::check(rustscape_mixed_take_snapshot(native(), snapshot.handle_.out()));
    return snapshot;
  }
  /// Returns to a saved state, any number of times. Edges and messages that were
  /// taken since then stay taken.
  void restore(const MixedSnapshot &snapshot) {
    detail::check(rustscape_mixed_restore(native(), snapshot.native()));
  }

  /// The object of the C interface.
  rustscape_mixed *native() const noexcept { return handle_.get(); }

 private:
  friend class MixedModel;
  MixedSimulation() = default;
  detail::Handle<rustscape_mixed, rustscape_mixed_release> handle_;
};

/// A compiled model with a digital and an analog part. It never changes.
class MixedModel {
 public:
  /// The analog part, which shows inputs, parameters, variables and functions.
  CompiledModel analog() const {
    CompiledModel analog;
    detail::check(rustscape_mixed_model_analog(native(), analog.handle_.out()));
    return analog;
  }
  /// The digital part, if there is one.
  std::optional<DigitalModel> digital() const {
    DigitalModel digital;
    detail::check(rustscape_mixed_model_digital(native(), digital.handle_.out()));
    if (!digital.handle_) {
      return std::nullopt;
    }
    return digital;
  }
  /// The names of the pins, in the order that edges use.
  std::vector<std::string> pins() const {
    return detail::ask(rustscape_mixed_model_pins, native());
  }
  /// What is probably wrong but does not prevent using the model.
  std::vector<Message> warnings() const {
    return detail::ask(rustscape_mixed_model_warnings, native());
  }

  /// The converters that were inserted into a program in Verilog-AMS.
  std::vector<Converter> converters() const {
    detail::Handle<rustscape_converters, rustscape_converters_release> handle;
    detail::check(rustscape_mixed_model_converters(native(), handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_converters_count(handle.get(), &count));
    std::vector<Converter> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_converter>();
      detail::check(rustscape_converters_get(handle.get(), index, &own));
      Converter converter{own.path,   own.module,  own.rule,  own.flow, own.analog,
                          own.digital, own.above, {},        {}};
      const char *name = nullptr;
      const char *value = nullptr;
      for (std::size_t position = 0; position < own.below_count; ++position) {
        detail::check(rustscape_converters_below(handle.get(), index, position, &name));
        converter.below.emplace_back(name);
      }
      for (std::size_t position = 0; position < own.parameter_count; ++position) {
        detail::check(
            rustscape_converters_parameter(handle.get(), index, position, &name, &value));
        converter.parameters.emplace_back(name, value);
      }
      list.push_back(std::move(converter));
    }
    return list;
  }

  /// Prepares a run.
  MixedSimulation simulate(const Options &options = Options()) const {
    MixedSimulation run;
    detail::check(rustscape_mixed_model_simulate(native(), detail::RunChoices(options).get(),
                                                 run.handle_.out()));
    return run;
  }

  const rustscape_mixed_model *native() const noexcept { return handle_.get(); }

 private:
  friend class Model;
  friend class Project;
  MixedModel() = default;
  detail::Handle<rustscape_mixed_model, rustscape_mixed_model_release> handle_;
};

inline MixedModel Model::coupled(const DigitalModel *digital, const std::vector<Link> &links,
                                 const CompileOptions &options) const {
  MixedModel model;
  detail::check(rustscape_model_couple(native(), digital == nullptr ? nullptr : digital->native(),
                                       detail::connect(links).get(),
                                       detail::CompileChoices(options).get(),
                                       model.handle_.out()));
  return model;
}

/// How a netlist is read.
struct NetlistOptions {
  /// The program that it was written for: `ngspice`, `ltspice` or `pspice`.
  std::string dialect = "ngspice";
  /// Directories from which files may be included, besides that of the netlist.
  std::vector<std::string> libraries;
  /// Other values for parameters of the circuit. `temp` is the temperature in
  /// degrees Celsius.
  std::vector<std::pair<std::string, std::string>> parameters;
};

/// The result of an analysis of a netlist, in columns of the same length.
class Table {
 public:
  /// A column with its unit.
  struct Head {
    std::string name;
    std::string unit;
  };

  /// The columns. The first have what was swept: the name of a source, or
  /// `frequency`. A complex value has the columns `out.v.re` and `out.v.im`.
  std::vector<Head> heads() const {
    std::size_t count = 0;
    detail::check(rustscape_table_size(native(), &count, nullptr));
    std::vector<Head> list;
    for (std::size_t index = 0; index < count; ++index) {
      const char *name = nullptr;
      const char *unit = nullptr;
      detail::check(rustscape_table_head(native(), index, &name, &unit));
      list.push_back({name, unit});
    }
    return list;
  }
  /// The number of values in each column.
  std::size_t size() const {
    std::size_t rows = 0;
    detail::check(rustscape_table_size(native(), nullptr, &rows));
    return rows;
  }
  /// The values of a column. They belong to the table.
  Numbers column(const std::string &name) const {
    const double *values = nullptr;
    std::size_t count = 0;
    detail::check(rustscape_table_column(native(), detail::text(name), &values, &count));
    return Numbers(values, count);
  }
  /// What looked suspicious during the analysis.
  std::vector<Message> warnings() const { return detail::ask(rustscape_table_warnings, native()); }
  /// Writes it to a file, whose name ends in `.csv`.
  void save(const std::string &path) const {
    detail::check(rustscape_table_save(native(), detail::text(path)));
  }

  const rustscape_table *native() const noexcept { return handle_.get(); }

 private:
  friend class Netlist;
  Table() = default;
  detail::Handle<rustscape_table, rustscape_table_release> handle_;
};

/// A circuit from a SPICE netlist, which says itself what to compute. Analyses
/// have their position in `analyses`.
class Netlist {
 public:
  /// Reads a file.
  static Netlist open(const std::string &path, const NetlistOptions &options = NetlistOptions()) {
    return read(options, [&](const rustscape_netlist_options *own, rustscape_netlist **out) {
      return rustscape_netlist_open(detail::text(path), own, out);
    });
  }
  /// Reads a text. The name stands for its path in messages.
  static Netlist from_text(const std::string &name, const std::string &text,
                           const NetlistOptions &options = NetlistOptions()) {
    return read(options, [&](const rustscape_netlist_options *own, rustscape_netlist **out) {
      return rustscape_netlist_from_text(detail::text(name), detail::text(text), own, out);
    });
  }

  /// The first line.
  std::string title() const {
    const char *title = nullptr;
    detail::check(rustscape_netlist_title(native(), &title));
    return title;
  }
  /// What was ignored or is probably wrong.
  std::vector<Message> warnings() const {
    return detail::ask(rustscape_netlist_warnings, native());
  }
  /// What the netlist asks to compute: `op`, `dc`, `ac` or `tran` for each
  /// analysis.
  std::vector<std::string> analyses() const {
    return detail::ask(rustscape_netlist_analyses, native());
  }
  /// The circuit as a model for other uses. Waveforms count if the analysis is
  /// `tran`, otherwise constant values.
  Model model(std::size_t analysis) const {
    Model model;
    detail::check(rustscape_netlist_model(native(), analysis, model.handle_.out()));
    return model;
  }
  /// Computes `op`, `dc` or `ac`. Options that still have their defaults are
  /// those that the netlist asks for.
  Table run(std::size_t analysis, const Options &options = Options()) const {
    Table table;
    detail::check(rustscape_netlist_run(native(), analysis, detail::RunChoices(options).get(),
                                        table.handle_.out()));
    return table;
  }
  /// Prepares the run of `tran`, which `Simulation::run` completes. `stop` always
  /// comes from the netlist.
  Simulation simulate(std::size_t analysis, const Options &options = Options()) const {
    Simulation simulation;
    detail::check(rustscape_netlist_simulate(native(), analysis,
                                             detail::RunChoices(options).get(),
                                             simulation.handle_.out()));
    return simulation;
  }

  const rustscape_netlist *native() const noexcept { return handle_.get(); }

 private:
  Netlist() = default;

  template <typename Call>
  static Netlist read(const NetlistOptions &options, Call call) {
    const detail::Texts libraries(options.libraries);
    const detail::Pairs parameters(options.parameters);
    rustscape_netlist_options own{};
    detail::check(rustscape_netlist_options_init(&own, sizeof own));
    own.dialect = detail::text(options.dialect);
    own.libraries = libraries.data();
    own.library_count = libraries.size();
    own.parameter_names = parameters.names();
    own.parameter_values = parameters.values();
    own.parameter_count = parameters.size();
    Netlist netlist;
    detail::check(call(&own, netlist.handle_.out()));
    return netlist;
  }

  detail::Handle<rustscape_netlist, rustscape_netlist_release> handle_;
};

/// What a text needs that a STEP file does not say.
struct AssemblyOptions {
  /// The name of a new mechanism; without one, it is made from that of the file.
  std::string name;
  /// The path of the STEP file from the folder of the text, with `/`. Without one,
  /// a new text names the file as if both were in one folder, and an old one keeps
  /// its path.
  std::string file;
  /// The density in kg/m^3 of all parts for which `masses` has nothing.
  std::optional<double> density;
  /// Parts, such as `bolt#2`, and their masses: a density such as `2700 kg/m^3`, a
  /// mass such as `0.8 kg`, or mass, centre and principal moments about the centre
  /// by hand, such as `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`.
  std::vector<std::pair<std::string, std::string>> masses;
};

/// A part of a STEP file that has solids.
struct AssemblyPart {
  /// How texts and options name it, such as `bolt#2`.
  std::string name;
  /// The bodies that are this part.
  std::vector<std::string> bodies;
  std::size_t solids = 0;
  /// In m^3, and how much of it may be wrong. Nothing here is there if the part
  /// cannot be computed.
  std::optional<double> volume;
  std::optional<double> volume_error;
  /// In kg, if the options say its density or mass.
  std::optional<double> mass;
  /// The centre of mass in m.
  std::optional<std::array<double, 3>> centre;
  /// About the centre in kg*m^2, with the products of inertia as they are in the
  /// matrix. Known if the mass is.
  std::optional<Matrix> inertia;
  /// Why it cannot be computed.
  std::optional<std::string> problem;
};

/// A hole, a pin or a flat face, as its part sees it.
struct AssemblyFeature {
  /// `hole`, `pin` or `flat`.
  std::string kind;
  /// Its middle in m.
  std::array<double, 3> position{};
  /// The direction of its axis, or out of a flat face.
  std::array<double, 3> axis{};
  /// Of a hole or pin, in m.
  std::optional<double> radius;
  std::optional<double> length;
  /// Of a flat face, in m^2.
  std::optional<double> area;
};

/// One use of a part, which is a body of the mechanism.
struct AssemblyBody {
  std::string name;
  /// The names in the file of the assemblies around it and its own, with `/`
  /// between them.
  std::string path;
  /// Its part, as texts and options name it.
  std::string part;
  /// Where it is in the whole file, in m.
  std::array<double, 3> position{};
  /// How it is turned. The columns are the axes of the part.
  Matrix rotation;
};

/// A joint that the shapes of two bodies suggest.
struct AssemblyJoint {
  /// The word for it in texts, such as `revolute`.
  std::string kind;
  /// What else the shapes permit.
  std::vector<std::string> others;
  /// `high`, `medium` or `low`.
  std::string confidence;
  /// Whether nothing speaks against accepting it without a look.
  bool clear = false;
  std::string reason;
  /// The two bodies in the order of the file.
  std::array<std::string, 2> bodies;
  /// A place on its axis in the whole file in m, and its direction.
  std::array<double, 3> position{};
  std::array<double, 3> axis{};
};

/// A joint that the program wants.
struct JointChoice {
  JointChoice(std::size_t own_joint, std::string own_name = {}, std::string own_kind = {})
      : joint(own_joint), name(std::move(own_name)), kind(std::move(own_kind)) {}

  /// Its place in `Assembly::joints`, counted from 0.
  std::size_t joint;
  /// Its name in the text; one is made without it.
  std::string name;
  /// Another kind than the proposed one: `revolute`, `prismatic`, `cylindrical` or
  /// `fixed`.
  std::string kind;
};

/// One difference between a file and the text that was made from it.
struct AssemblyChange {
  /// `added`, `removed`, `reshaped`, `moved` or `renamed`.
  std::string kind;
  /// The bodies that it is about.
  std::vector<std::string> bodies;
  /// The change in words.
  std::string text;
};

/// A mechanism as text, with what there is to say about it.
struct AssemblyText {
  /// The mechanism in Scape.
  std::string text;
  /// What an update found to be different in the file.
  std::vector<AssemblyChange> changes;
  /// Warnings and notes, such as which bodies have no joint yet.
  std::vector<Message> messages;
};

/// The parts of a STEP file in their places, which become a mechanism. No function
/// writes a file. `docs/cad.md` explains all of it.
class Assembly {
 public:
  /// Reads a STEP file, which ends in `.step` or `.stp`.
  static Assembly open(const std::string &path) {
    Assembly assembly;
    detail::check(rustscape_assembly_open(detail::text(path), assembly.handle_.out()));
    return assembly;
  }
  /// Reads the content of a STEP file. Texts name it by `name`.
  static Assembly from_text(const std::string &name, const std::string &text) {
    Assembly assembly;
    detail::check(rustscape_assembly_from_text(detail::text(name), detail::text(text),
                                               assembly.handle_.out()));
    return assembly;
  }

  /// What was left out of the file or is not known.
  std::vector<Message> warnings() const {
    return detail::ask(rustscape_assembly_warnings, native());
  }

  /// The parts with the masses that the options give them. A part that cannot be
  /// computed has a problem, and the others are there.
  std::vector<AssemblyPart> parts(const AssemblyOptions &options = AssemblyOptions()) const {
    detail::Handle<rustscape_assembly_parts, rustscape_assembly_parts_release> handle;
    detail::check(rustscape_assembly_list_parts(native(), Choices(options).get(), handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_assembly_parts_count(handle.get(), &count));
    std::vector<AssemblyPart> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_assembly_part>();
      detail::check(rustscape_assembly_parts_get(handle.get(), index, &own));
      AssemblyPart part;
      part.name = own.name;
      part.bodies = names(own.body_count, [&](std::size_t body, const char **name) {
        return rustscape_assembly_parts_body(handle.get(), index, body, name);
      });
      part.solids = own.solid_count;
      part.volume = known(own.volume);
      part.volume_error = known(own.volume_error);
      part.mass = known(own.mass);
      if (own.centre != nullptr) {
        part.centre = three(own.centre);
      }
      if (own.inertia != nullptr) {
        part.inertia = nine(own.inertia);
      }
      part.problem = detail::optional_text(own.problem);
      list.push_back(std::move(part));
    }
    return list;
  }

  /// The holes, pins and flat faces of a part, which can be empty if it is the only
  /// one. Holes come first, then pins, then flat faces, the largest first.
  std::vector<AssemblyFeature> features(const std::string &part = {}) const {
    detail::Handle<rustscape_assembly_features, rustscape_assembly_features_release> handle;
    detail::check(rustscape_assembly_list_features(native(), detail::text_or_null(part),
                                                   handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_assembly_features_count(handle.get(), &count));
    std::vector<AssemblyFeature> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_assembly_feature>();
      detail::check(rustscape_assembly_features_get(handle.get(), index, &own));
      AssemblyFeature feature;
      feature.kind = own.kind;
      feature.position = three(own.position);
      feature.axis = three(own.axis);
      feature.radius = known(own.radius);
      feature.length = known(own.length);
      feature.area = known(own.area);
      list.push_back(std::move(feature));
    }
    return list;
  }

  /// All uses of parts, in the order of the file.
  std::vector<AssemblyBody> bodies() const {
    detail::Handle<rustscape_assembly_bodies, rustscape_assembly_bodies_release> handle;
    detail::check(rustscape_assembly_list_bodies(native(), handle.out()));
    std::size_t count = 0;
    detail::check(rustscape_assembly_bodies_count(handle.get(), &count));
    std::vector<AssemblyBody> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_assembly_body>();
      detail::check(rustscape_assembly_bodies_get(handle.get(), index, &own));
      AssemblyBody body;
      body.name = own.name;
      body.path = own.path;
      body.part = own.part;
      body.position = three(own.position);
      body.rotation = nine(own.rotation);
      list.push_back(std::move(body));
    }
    return list;
  }

  /// The joints that the shapes suggest, those with the highest confidence first.
  std::vector<AssemblyJoint> joints() const {
    detail::Handle<rustscape_assembly_joints, rustscape_assembly_joints_release> handle;
    detail::check(rustscape_assembly_list_joints(native(), handle.out(), nullptr));
    std::size_t count = 0;
    detail::check(rustscape_assembly_joints_count(handle.get(), &count));
    std::vector<AssemblyJoint> list;
    for (std::size_t index = 0; index < count; ++index) {
      auto own = detail::sized<rustscape_assembly_joint>();
      detail::check(rustscape_assembly_joints_get(handle.get(), index, &own));
      AssemblyJoint joint;
      joint.kind = own.kind;
      joint.others = names(own.other_count, [&](std::size_t other, const char **kind) {
        return rustscape_assembly_joints_other(handle.get(), index, other, kind);
      });
      joint.confidence = own.confidence;
      joint.clear = own.clear != 0;
      joint.reason = own.reason;
      joint.bodies = {own.first, own.second};
      joint.position = three(own.position);
      joint.axis = three(own.axis);
      list.push_back(std::move(joint));
    }
    return list;
  }
  /// What about the joints is not certain or not possible.
  std::vector<Message> notes() const {
    detail::Handle<rustscape_assembly_joints, rustscape_assembly_joints_release> handle;
    detail::MessagesHandle notes;
    detail::check(rustscape_assembly_list_joints(native(), handle.out(), notes.out()));
    return detail::read(notes);
  }

  /// A mechanism in which every use of a part is a body that keeps its place in the
  /// file. The options must have a density.
  AssemblyText write(const AssemblyOptions &options) const {
    TextHandle handle;
    detail::check(rustscape_assembly_write(native(), Choices(options).get(), handle.out()));
    return read(handle);
  }
  /// Puts joints of `joints` into a text. `base` is the body from which the others
  /// are reached; it can be empty if the text already says which of two bodies hangs
  /// on the other.
  AssemblyText accept(const std::string &text, const std::vector<JointChoice> &joints,
                      const std::string &base = {}) const {
    std::vector<std::size_t> places;
    for (const JointChoice &own : joints) {
      places.push_back(own.joint);
    }
    const detail::Texts kinds(joints, [](const JointChoice &own) -> const std::string & {
      return own.kind;
    });
    const detail::Texts names(joints, [](const JointChoice &own) -> const std::string & {
      return own.name;
    });
    TextHandle handle;
    detail::check(rustscape_assembly_accept(native(), detail::text(text), places.data(),
                                            kinds.data(), names.data(), places.size(),
                                            detail::text_or_null(base), handle.out()));
    return read(handle);
  }
  /// Puts all joints into a text that are clear and that it does not have yet.
  AssemblyText accept_clear(const std::string &text, const std::string &base = {}) const {
    TextHandle handle;
    detail::check(rustscape_assembly_accept_clear(native(), detail::text(text),
                                                  detail::text_or_null(base), handle.out()));
    return read(handle);
  }
  /// Brings a text up to date with this file, a newer state of the one that it was
  /// made from. Joints, names and comments of the user stay. The options are about
  /// new parts.
  AssemblyText update(const std::string &text,
                      const AssemblyOptions &options = AssemblyOptions()) const {
    TextHandle handle;
    detail::check(rustscape_assembly_update(native(), detail::text(text), Choices(options).get(),
                                            handle.out()));
    return read(handle);
  }

  const rustscape_assembly *native() const noexcept { return handle_.get(); }

 private:
  using TextHandle = detail::Handle<rustscape_assembly_text, rustscape_assembly_text_release>;

  /// Options for the library. The original must stay alive.
  class Choices {
   public:
    explicit Choices(const AssemblyOptions &options) : masses_(options.masses) {
      detail::check(rustscape_assembly_options_init(&own_, sizeof own_));
      own_.name = detail::text_or_null(options.name);
      own_.file = detail::text_or_null(options.file);
      own_.density = detail::chosen(options.density);
      own_.parts = masses_.names();
      own_.masses = masses_.values();
      own_.mass_count = masses_.size();
    }
    Choices(const Choices &) = delete;
    Choices &operator=(const Choices &) = delete;

    const rustscape_assembly_options *get() const noexcept { return &own_; }

   private:
    detail::Pairs masses_;
    rustscape_assembly_options own_{};
  };

  Assembly() = default;

  template <typename Ask>
  static std::vector<std::string> names(std::size_t count, Ask ask) {
    std::vector<std::string> list;
    for (std::size_t index = 0; index < count; ++index) {
      const char *name = nullptr;
      detail::check(ask(index, &name));
      list.emplace_back(name);
    }
    return list;
  }
  static std::array<double, 3> three(const double *own) { return {own[0], own[1], own[2]}; }
  static Matrix nine(const double *own) {
    Matrix matrix;
    matrix.rows = 3;
    matrix.columns = 3;
    matrix.values.assign(own, own + 9);
    return matrix;
  }
  static std::optional<double> known(double own) {
    // Only numbers that are not NaN equal themselves.
    return own == own ? std::optional<double>(own) : std::nullopt;
  }

  static AssemblyText read(const TextHandle &handle) {
    AssemblyText text;
    const char *own = nullptr;
    detail::check(rustscape_assembly_text_get(handle.get(), &own));
    text.text = own;
    text.messages = detail::ask(rustscape_assembly_text_messages, handle.get());
    std::size_t count = 0;
    detail::check(rustscape_assembly_text_change_count(handle.get(), &count));
    for (std::size_t index = 0; index < count; ++index) {
      auto change = detail::sized<rustscape_assembly_change>();
      detail::check(rustscape_assembly_text_change(handle.get(), index, &change));
      AssemblyChange found;
      found.kind = change.kind;
      found.text = change.text;
      found.bodies = names(change.body_count, [&](std::size_t body, const char **name) {
        return rustscape_assembly_text_change_body(handle.get(), index, body, name);
      });
      text.changes.push_back(std::move(found));
    }
    return text;
  }

  detail::Handle<rustscape_assembly, rustscape_assembly_release> handle_;
};

/// Files, directories and texts with models. All paths are UTF-8.
class Project {
 public:
  /// A project with only the built-in library.
  Project() {
    if (rustscape_abi_is_compatible(RUSTSCAPE_ABI_MAJOR, RUSTSCAPE_ABI_MINOR) == 0) {
      throw detail::simple_error("invalid-argument", "version " + version() +
                                                         " of the library does not fit the "
                                                         "headers of this program");
    }
    detail::check(rustscape_project_new(handle_.out()));
  }

  /// A project with a model file or a directory.
  static Project open(const std::string &path) {
    Project project;
    project.add_path(path);
    return project;
  }

  /// A project with one text, as if it stood in a file with this path below the
  /// root, such as `pumps/gear.scape`.
  static Project from_text(const std::string &path, const std::string &text) {
    Project project;
    project.add_text(path, text);
    return project;
  }

  /// Adds a model file or a directory. A file that ends in `.osdi` holds compiled
  /// compact models. It is native code, which can do anything from now on: name
  /// only a file that you trust.
  Project &add_path(const std::string &path) {
    detail::check(rustscape_project_add_path(handle_.get(), detail::text(path)));
    return *this;
  }
  /// Adds a file or directory with definitions that the models use.
  Project &add_library(const std::string &path) {
    detail::check(rustscape_project_add_library(handle_.get(), detail::text(path)));
    return *this;
  }
  /// Adds a text as if it stood in a file with this path below the root.
  Project &add_text(const std::string &path, const std::string &text) {
    detail::check(
        rustscape_project_add_text(handle_.get(), detail::text(path), detail::text(text)));
    return *this;
  }

  /// Adds a file in Verilog-A, which ends in `.va`, whose modules the components
  /// use. To a project in digital Verilog, it adds another file with `.v`.
  Project &add_verilog(const std::string &path) {
    detail::check(rustscape_project_add_verilog(handle_.get(), detail::text(path)));
    return *this;
  }
  /// Says which domain nets of a discipline have in files in Verilog-A, such as
  /// `foundation.electrical.electrical`. The usual disciplines have one.
  Project &add_discipline(const std::string &name, const std::string &domain) {
    detail::check(rustscape_project_add_discipline(handle_.get(), detail::text(name),
                                                   detail::text(domain)));
    return *this;
  }
  /// Declares a function that equations of components in Scape call by its name,
  /// and that `Simulation::set_function` supplies. `arguments` and `result` are
  /// units, such as `m/s`, or `1` for a number.
  Project &add_function(const std::string &name, const std::vector<std::string> &arguments,
                        const std::string &result) {
    const detail::Texts units(arguments);
    detail::check(rustscape_project_add_function(handle_.get(), detail::text(name), units.data(),
                                                 units.size(), detail::text(result)));
    return *this;
  }

  /// Adds a robot from a file in URDF as a component with the name of the robot.
  /// Each driven joint has a port with its name.
  Project &add_robot(const std::string &path) {
    detail::check(rustscape_project_add_robot(handle_.get(), detail::text(path)));
    return *this;
  }
  /// Adds a robot with its meshes, whose files are in the folder `meshes`. Paths
  /// with `package://` begin there, and no file outside it is read.
  Project &add_robot(const std::string &path, const std::string &meshes) {
    detail::check(rustscape_project_add_robot_with_meshes(handle_.get(), detail::text(path),
                                                          detail::text(meshes)));
    return *this;
  }
  /// Adds a simulation unit of FMI 2.0 or 3.0 as a component with this name, or
  /// with that of the file if it is empty. Returns what the user should know.
  /// Each run loads the library in it, which is code of others.
  std::vector<Message> add_unit(const std::string &path, const std::string &name = {},
                                const UnitOptions &options = UnitOptions()) {
    const detail::Texts outputs(options.outputs);
    rustscape_unit_options own{};
    detail::check(rustscape_unit_options_init(&own, sizeof own));
    own.kind = detail::text(options.kind);
    own.step = detail::chosen(options.step);
    own.tolerance = detail::chosen(options.tolerance);
    own.outputs = outputs.data();
    own.output_count = outputs.size();
    own.isolate = options.isolate ? 1 : 0;
    own.host = detail::text_or_null(options.host);
    own.time_limit = detail::chosen(options.time_limit);
    detail::MessagesHandle notes;
    detail::check(rustscape_project_add_unit(handle_.get(), detail::text(path),
                                             detail::text_or_null(name), &own, notes.out()));
    return detail::read(notes);
  }
  /// Answers models in Verilog-A and compiled ones that ask the simulator for a
  /// value with `$simparam`, such as `gmin`.
  Project &set_simulator_value(const std::string &name, double value) {
    detail::check(rustscape_project_set_simulator_value(handle_.get(), detail::text(name), value));
    return *this;
  }
  /// Says for which program the netlists among the files were written: `ngspice`,
  /// `ltspice` or `pspice`.
  Project &set_dialect(const std::string &name) {
    detail::check(rustscape_project_set_dialect(handle_.get(), detail::text(name)));
    return *this;
  }

  /// The names of all components that can be built.
  std::vector<std::string> components() const {
    return detail::ask(rustscape_project_components, native());
  }
  /// Looks for mistakes in all files without building a complete model.
  std::vector<Message> check() const { return detail::ask(rustscape_project_check, native()); }

  /// Builds a component. An empty name stands for the only one. The overrides
  /// change parameters and start values, such as `{"R", "4.7 kOhm"}`.
  Model model(const std::string &component = {},
              const std::vector<std::pair<std::string, std::string>> &overrides = {}) const {
    const detail::Pairs pairs(overrides);
    Model model;
    detail::check(rustscape_project_model(native(), detail::text_or_null(component),
                                          pairs.names(), pairs.values(), pairs.size(),
                                          model.handle_.out()));
    return model;
  }

  /// Builds a component with faults that can happen during a run, such as
  /// `lamp.burnt(from = 2 ms)`, `open(coil.p)` for a wire, or
  /// `touch(a.p, b.n, from = call)`.
  Model model_with_faults(const std::string &component,
                          const std::vector<std::pair<std::string, std::string>> &overrides,
                          const std::vector<std::string> &faults) const {
    const detail::Pairs pairs(overrides);
    const detail::Texts chosen(faults);
    Model model;
    detail::check(rustscape_project_model_with_faults(
        native(), detail::text_or_null(component), pairs.names(), pairs.values(), pairs.size(),
        chosen.data(), chosen.size(), model.handle_.out()));
    return model;
  }

  /// Compares a model without faults with runs that have some. The runs use all
  /// processors, and the table does not depend on their number. A run that fails
  /// has its error in the table, and the others go on.
  FaultTable fault_study(const FaultStudy &study) const {
    const detail::Pairs pairs(study.overrides);
    const detail::Texts cases(study.cases);
    const detail::Texts outputs(study.outputs);
    const detail::Study sweep(study.sweep);
    rustscape_fault_study own{};
    detail::check(rustscape_fault_study_init(&own, sizeof own));
    own.component = detail::text_or_null(study.component);
    own.names = pairs.names();
    own.values = pairs.values();
    own.value_count = pairs.size();
    own.cases = cases.data();
    own.case_count = cases.size();
    own.outputs = outputs.data();
    own.output_count = outputs.size();
    FaultTable table;
    const rustscape_status status = rustscape_project_fault_study(
        native(), &own, detail::CompileChoices(study.compile).get(),
        detail::RunChoices(study.run).get(), sweep.get(), table.handle_.out());
    sweep.rethrow();
    detail::check(status);
    const rustscape_fault_table *found = table.handle_.get();
    table.outputs = detail::ask(rustscape_fault_table_outputs, found);
    std::size_t count = 0;
    detail::check(rustscape_fault_table_count(found, &count));
    table.cases.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
      table.cases.push_back(fault_case(found, index));
    }
    return table;
  }

  /// Finds the best design of a component like `Simulation::optimise`, and builds
  /// models again for what cannot change in one that is ready to run, such as the
  /// size of an array. What can be chosen becomes adjustable by itself.
  Optimum optimise(const DesignProblem &problem, const DesignStudy &study = DesignStudy()) const {
    const detail::Pairs pairs(study.overrides);
    detail::Search search(study.search);
    detail::check(rustscape_project_optimise(
        native(), detail::text_or_null(study.component), pairs.names(), pairs.values(),
        pairs.size(), problem.native(), detail::CompileChoices(study.compile).get(),
        detail::RunChoices(study.run).get(), search.get(), search.out()));
    return search.answer();
  }

  /// Whether this is a design in digital Verilog.
  bool is_digital() const {
    std::int32_t digital = 0;
    detail::check(rustscape_project_is_digital(native(), &digital));
    return digital != 0;
  }

  /// Builds a design in digital Verilog. An empty name stands for all modules
  /// that no other one uses. The overrides change parameters, such as
  /// `{"WIDTH", "8"}`.
  DigitalModel digital(
      const std::string &module = {},
      const std::vector<std::pair<std::string, std::string>> &overrides = {}) const {
    const detail::Pairs pairs(overrides);
    DigitalModel model;
    detail::check(rustscape_project_digital(native(), detail::text_or_null(module),
                                            pairs.names(), pairs.values(), pairs.size(),
                                            model.handle_.out()));
    return model;
  }

  /// Whether this is a program in Verilog-AMS with a digital and an analog part.
  bool is_mixed() const {
    std::int32_t mixed = 0;
    detail::check(rustscape_project_is_mixed(native(), &mixed));
    return mixed != 0;
  }

  /// Builds and compiles a program in Verilog-AMS. An empty name stands for all
  /// modules that no other one uses.
  MixedModel mixed(const std::string &module = {},
                   const std::vector<std::pair<std::string, std::string>> &overrides = {},
                   const MixedOptions &options = MixedOptions()) const {
    const detail::Pairs pairs(overrides);
    rustscape_mixed_options own{};
    detail::check(rustscape_mixed_options_init(&own, sizeof own));
    own.detailed = options.detailed ? 1 : 0;
    own.rules = detail::text_or_null(options.rules);
    MixedModel model;
    detail::check(rustscape_project_mixed(
        native(), detail::text_or_null(module), pairs.names(), pairs.values(), pairs.size(), &own,
        detail::connect(options.links).get(), detail::CompileChoices(options.compile).get(),
        model.handle_.out()));
    return model;
  }

  const rustscape_project *native() const noexcept { return handle_.get(); }

 private:
  static FaultCase fault_case(const rustscape_fault_table *table, std::size_t index) {
    auto own = detail::sized<rustscape_fault_case>();
    detail::check(rustscape_fault_table_get(table, index, &own));
    FaultCase found;
    found.faults = own.faults;
    found.outcome = static_cast<SampleOutcome>(own.outcome);
    const Numbers values(own.values, own.value_count);
    found.values.assign(values.begin(), values.end());
    // Only numbers that are not NaN equal themselves.
    if (own.began == own.began) {
      found.began = own.began;
    }
    if (own.ended == own.ended) {
      found.ended = own.ended;
    }
    detail::FaultChangesHandle changes;
    detail::check(rustscape_fault_table_changes(table, index, changes.out()));
    found.changes = detail::read(changes);
    detail::ResultsHandle results;
    detail::check(rustscape_fault_table_results(table, index, results.out()));
    if (results) {
      found.results.emplace(std::move(results));
    }
    detail::ErrorHandle error;
    detail::check(rustscape_fault_table_error(table, index, error.out()));
    if (error) {
      found.error = std::move(detail::read(error).error);
    }
    return found;
  }

  detail::Handle<rustscape_project, rustscape_project_release> handle_;
};

}  // namespace rustscape

#endif  // RUSTSCAPE_HPP
