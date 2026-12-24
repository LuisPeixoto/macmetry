# Peripherals

The **Peripherals** view shows what is plugged in, what runs slower than it could, and the batteries of wireless
accessories.

## Devices

USB devices and hubs, with the speed each is connected at and the hub it is behind, and Thunderbolt devices by name.

**Supports** is what a USB device itself declares, in the descriptor every USB 2.01 or later device carries (the
Binary device Object Store). macmetry asks for it once, with the same standard request a computer sends when the device
is plugged in; nothing is written and the device is not opened. A device that declares nothing shows a dash and is
never called slow. The USB version a device reports is not proof of its speed, so it is not used.

## Slow connections

A warning appears when a device declares a faster speed than the one it is connected at, and says whether a hub in
between is what limits it. Otherwise the cable or the port is the thing to change. Hubs get no warning: the USB 2 half
of a USB 3 hub would always look slow.

## Batteries

Apple's keyboards, mice and trackpads, and Bluetooth devices that tell macOS their level, such as each earphone and the
case. Only connected devices are listed. Addresses and serial numbers are never read out.

## What has been confirmed

USB was tried on an Intel Mac. Thunderbolt and Bluetooth batteries are tested with sample data only and need
confirmation on real hardware; reports are welcome. Physical port positions, such as "left", are not reported by macOS.

In the terminal: `macmetry devices`. For an assistant: the `devices` [MCP tool](mcp-tools.md).
