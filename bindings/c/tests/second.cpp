// The header can be used in several files of one program.

#include <rustscape.hpp>

std::size_t components_of(const std::string &text) {
  return rustscape::Project::from_text("some.scape", text).components().size();
}
