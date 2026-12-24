// The same as `heater.c` in C++.

#include <cmath>
#include <iostream>

#include <rustscape.hpp>

int main() {
  try {
    rustscape::Options options;
    options.stop = 10000.0;
    rustscape::Simulation run =
        rustscape::Project::open(MODELS "/heater.scape").model().compile().simulate(options);
    run.set("power", 1.0, "kW");
    run.run();
    const double warmer = run.value("warmer");
    std::cout << warmer << " K warmer\n";
    return std::fabs(warmer - 25.0 * (1.0 - std::exp(-8.0))) > 0.01 ? 1 : 0;
  } catch (const rustscape::Error &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
