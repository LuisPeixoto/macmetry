# My Macs

Your other Macs side by side, over your local network. It is **off until you turn it on**, and while it is off
macmetry opens no port and announces nothing.

## Pairing

On both Macs, open **My Macs**, turn it on and press **Pair**. On one of them choose the other, found with Bonjour, or
type its address (`name.local:port`, shown in the same window). Both show the same six digits: confirm on both only if
they match. A Mac takes a pairing only for the two minutes after you press Pair, and one at a time.

macOS asks to let macmetry use the local network the first time. If the other Mac does not appear, a firewall or the
router may be blocking Bonjour; typing the address can still work.

## What a paired Mac sees

The name you give this Mac, its chip and macOS version, processor, memory and disk use, temperature, today's energy,
drive health and the number of active alerts. **Never** apps, processes, files, addresses or serial numbers. There is
no message that asks a Mac to do anything.

**Unpair** on either side ends it: that Mac stops being asked and answered.

## Reading the panel

Each Mac is asked every ten seconds. One that stops answering keeps its last numbers and says how long ago it was
seen. **CSV** and **JSON** save what each Mac last said, all of them or one.

## How it is protected

The connection is encrypted with the Noise protocol (`XX`, with 25519, ChaCha20-Poly1305 and BLAKE2s). Each side
keeps the other's key, so another machine with the same name is not believed. Before showing the code, the side that
connects commits to a random number, which stops someone in the middle from trying keys until the codes match. The
private key is in `fleet.json` in macmetry's data folder, readable only by you. See [SECURITY](../SECURITY.md).

## Limits

The two sides have been tried as two copies of the app on one Mac, not yet on two Macs.
