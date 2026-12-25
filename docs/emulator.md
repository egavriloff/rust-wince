# Emulator Setup

The project uses [CERF](https://github.com/gweslab/cerf)
for local Windows CE and Windows Mobile testing.

## Installation

Follow the upstream CERF documentation for build dependencies.

The repository provides Makefile targets for building,
installing, and launching the emulator.

## Reference Configuration

| Setting | Value |
| --- | --- |
| Device | Device Emulator 2008 VGA |
| OS | Windows Mobile 6 Professional |
| CPU | Intel XScale PXA270 |
| RAM | 128 MB |
| Display | 480 x 640 |
| Guest additions | Disabled |

See [ROM Images](rom-images.md) for official download sources.

## Local Files

Keep emulator installations, ROM images, and virtual
storage images under `.local/emulator/`.

## Application Testing

1. Build an application using `cargo wince build`.
2. Locate the executable under `target/wince/bin/`.
3. Transfer it to a virtual storage card using CERF.
4. Insert the virtual card into the emulated device.
5. Launch the executable from File Explorer.

## Hardware Validation

CERF is used for routine development and functional testing.

Physical HP iPAQ 214 testing is required for major SDK
milestones and toolchain changes.

Successful emulator tests do not guarantee identical
behavior on physical ARM hardware.
