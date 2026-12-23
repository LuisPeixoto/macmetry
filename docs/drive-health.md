# Drive health

Is the disk about to give up? macmetry asks each physical drive what it knows about itself (SMART, or the NVMe health
log) and says it in words. It is in **Disk > Health**, in `macmetry disk health`, and in the `drive_health` MCP tool.

It only reads. No password is asked for, no self-test is started and nothing is written to the drive. The drives are
asked every half hour, which can wake a sleeping hard disk.

## The verdict

| Verdict | When |
|---|---|
| **Good** | Nothing below applies |
| **Attention** | 80% or more of the rated life is used; the spare is within 10 points of the maker's threshold; a media error, a reallocated or a pending sector; 70 °C or more |
| **Replace soon** | The drive says it is failing; the spare is under the threshold; it turned read-only or reports degraded reliability; a SATA attribute that predicts failure reached its threshold |
| **No reading** | macOS offers nothing for this drive |

The reason is always written next to the verdict. **Good is not a guarantee**: drives do fail without warning, so keep a
backup whatever it says.

## Which drives answer

| Drive | |
|---|---|
| Internal NVMe and SATA | yes |
| USB drives and enclosures | almost never: macOS has no way to ask through USB |
| Disk images and network disks | not listed |

A number a drive does not report is shown as **Not reported**, never as zero. This is common on SATA: the numbers for
wear, spare and total written differ from maker to maker, so macmetry does not guess them. They are still in the raw
table, under **Show attributes**, which sorts, filters and copies as CSV.

## History and the estimate

While the app (or `macmetry record`) runs, one row per drive and day is kept for five years: bytes written, life used,
spare and media errors. After 14 days the Health tab draws what was written each day and how the wear moved, and
estimates the life left at the recent rate of writing.

The estimate is rough: drives report wear in whole percent, and a change in how you use the Mac changes it. It is not
shown while the wear is still 0%, because there is nothing to extrapolate from.

## Alerts

See [Alerts](alerts.md). **A drive may fail** is on by default; the alerts for wear, spare and temperature are one click
away.

## Privacy

The serial number is never stored, shown or sent. The history tells drives apart by a hash made from the model, the
serial number and the size. Neither the command line nor the MCP tool prints that hash, and the MCP tool leaves out the raw attributes too.

## What was checked

Read on an Intel Mac Pro with two NVMe drives, one SATA SSD and two USB drives. **Apple silicon internal drives have not
been confirmed on real hardware**; reports are welcome.
