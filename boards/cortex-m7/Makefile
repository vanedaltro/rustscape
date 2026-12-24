# Builds the measurement for a Cortex-M7. docs/realtime-boards.md has the commands.
#
#   make CLOCK_HZ=64000000 CASES=double

CASES ?= double
CLOCK_HZ ?= $(error say which clock the processor has after a reset, such as CLOCK_HZ=64000000)
# fpv5-d16 calculates with doubles in hardware, fpv5-sp-d16 only with floats.
FPU ?= fpv5-d16
CROSS ?= arm-none-eabi-

CC := $(CROSS)gcc
SIZE := $(CROSS)size

models := ../cases/$(CASES)
sources := main.c ../common/bench.c $(wildcard $(models)/*.c)
headers := $(wildcard ../common/*.h $(models)/*.h)
output := build/bench-$(CASES).elf

target := -mcpu=cortex-m7 -mthumb -mfloat-abi=hard -mfpu=$(FPU)
flags := -std=c99 -O2 -ffunction-sections -fdata-sections -ffp-contract=off \
	-Wall -Wextra -Werror -Wconversion -Wdouble-promotion \
	-I../common -I$(models) -DCLOCK_HZ=$(CLOCK_HZ)u

$(output): $(sources) $(headers) link.ld memory.ld Makefile
	@test -e $(models)/cases.c || { echo "write the cases first, see docs/realtime-boards.md"; exit 1; }
	@mkdir -p build
	$(CC) $(target) $(flags) -nostartfiles -T link.ld -Wl,--gc-sections --specs=nosys.specs \
		-o $@ $(sources) -lm
	$(SIZE) $@

.PHONY: clean
clean:
	rm -rf build
