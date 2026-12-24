# The same project with pkg-config, for Linux and macOS:
#
#   PKG_CONFIG_PATH=PREFIX/lib/pkgconfig make check

BUILD ?= build
PKG_CONFIG ?= pkg-config
MODELS := $(CURDIR)
RUSTSCAPE_CFLAGS := $(shell $(PKG_CONFIG) --cflags rustscape)
RUSTSCAPE_LIBS := $(shell $(PKG_CONFIG) --libs rustscape)
# Programs look for the library where it was installed.
RUSTSCAPE_LIBDIR := $(shell $(PKG_CONFIG) --variable=libdir rustscape)
# For a program that contains the library, name the file and its needs.
RUSTSCAPE_STATIC := $(RUSTSCAPE_LIBDIR)/librustscape_c.a \
	$(filter-out -lrustscape_c,$(shell $(PKG_CONFIG) --static --libs rustscape))

ifeq ($(RUSTSCAPE_LIBS),)
$(error pkg-config does not find rustscape; set PKG_CONFIG_PATH)
endif

PROGRAMS := $(BUILD)/heater $(BUILD)/heater_static $(BUILD)/heater_cpp
FLAGS := -DMODELS='"$(MODELS)"' $(RUSTSCAPE_CFLAGS)

all: $(PROGRAMS)

check: $(PROGRAMS)
	$(BUILD)/heater
	$(BUILD)/heater_static
	$(BUILD)/heater_cpp

$(BUILD)/heater: heater.c
	@mkdir -p $(BUILD)
	$(CC) -std=c11 $(FLAGS) $< -o $@ $(RUSTSCAPE_LIBS) -Wl,-rpath,$(RUSTSCAPE_LIBDIR) -lm

$(BUILD)/heater_static: heater.c
	@mkdir -p $(BUILD)
	$(CC) -std=c11 $(FLAGS) $< -o $@ $(RUSTSCAPE_STATIC) -lm

$(BUILD)/heater_cpp: heater.cpp
	@mkdir -p $(BUILD)
	$(CXX) -std=c++17 $(FLAGS) $< -o $@ $(RUSTSCAPE_LIBS) -Wl,-rpath,$(RUSTSCAPE_LIBDIR)

.PHONY: all check
