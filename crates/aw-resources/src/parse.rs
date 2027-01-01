//! The same small, strict profile expression for SDK and CLI.
use super::*;
use std::str::FromStr;

fn number<T: FromStr>(raw: &str) -> io::Result<T> {
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid("expected unsigned integer"));
    }
    raw.parse()
        .map_err(|_| invalid("invalid resource quantity"))
}

fn bytes(raw: &str) -> io::Result<u64> {
    let (n, unit) = raw.split_at(raw.find(|c: char| !c.is_ascii_digit()).unwrap_or(raw.len()));
    let scale = match unit {
        "" | "B" => 1,
        "KiB" => 1 << 10,
        "MiB" => 1 << 20,
        "GiB" => 1 << 30,
        "TiB" => 1 << 40,
        _ => return Err(invalid("expected bytes, KiB, MiB, GiB or TiB")),
    };
    number::<u64>(n)?
        .checked_mul(scale)
        .ok_or_else(|| invalid("byte limit overflow"))
}
fn once<T>(place: &mut Option<T>, value: T) -> io::Result<()> {
    if place.replace(value).is_some() {
        return Err(invalid("duplicate resource setting"));
    }
    Ok(())
}

impl FromStr for Resources {
    type Err = io::Error;
    fn from_str(raw: &str) -> io::Result<Self> {
        if raw.len() > 8192 {
            return Err(invalid("resource profile too long"));
        }
        let mut r = Self::default();
        for pair in raw.split(',') {
            let (key, v) = pair
                .trim()
                .split_once('=')
                .ok_or_else(|| invalid("expected resource=value"))?;
            match key {
                "memory-high" => once(&mut r.memory_high, bytes(v)?)?,
                "memory-max" => once(&mut r.memory_max, bytes(v)?)?,
                "swap-max" => once(&mut r.swap_max, bytes(v)?)?,
                "cpu-quota" => once(
                    &mut r.cpu_quota,
                    number(
                        v.strip_suffix('%')
                            .ok_or_else(|| invalid("expected CPU percentage"))?,
                    )?,
                )?,
                "cpu-weight" => once(&mut r.cpu_weight, number(v)?)?,
                "io-weight" => once(&mut r.io_weight, number(v)?)?,
                "tasks-max" => once(&mut r.tasks_max, number(v)?)?,
                "read-bps" | "write-bps" | "read-iops" | "write-iops" => {
                    let mut parts = v.split(':');
                    let mut next = || {
                        parts
                            .next()
                            .ok_or_else(|| invalid("expected MAJOR:MINOR:rate"))
                    };
                    let major = number(next()?)?;
                    let minor = number(next()?)?;
                    let rate = next()?;
                    if parts.next().is_some() {
                        return Err(invalid("unexpected rate suffix"));
                    }
                    let d = match r
                        .devices
                        .iter()
                        .position(|d| (d.major, d.minor) == (major, minor))
                    {
                        Some(i) => &mut r.devices[i],
                        None => {
                            if r.devices.len() == 32 {
                                return Err(invalid("too many I/O devices"));
                            }
                            r.devices.push(DeviceLimits {
                                major,
                                minor,
                                ..Default::default()
                            });
                            r.devices.last_mut().unwrap()
                        }
                    };
                    match key {
                        "read-bps" => once(&mut d.read_bps, bytes(rate)?)?,
                        "write-bps" => once(&mut d.write_bps, bytes(rate)?)?,
                        "read-iops" => once(&mut d.read_iops, number(rate)?)?,
                        _ => once(&mut d.write_iops, number(rate)?)?,
                    }
                }
                _ => return Err(invalid("unknown resource setting")),
            }
        }
        r.devices.sort_unstable_by_key(|d| (d.major, d.minor));
        r.validate()?;
        Ok(r)
    }
}

#[test]
fn quantities_do_not_silently_widen_limits() {
    let p: Resources =
        "cpu-quota=150%,memory-max=2GiB,swap-max=0,read-bps=8:0:4MiB,write-iops=8:0:100"
            .parse()
            .unwrap();
    assert_eq!(p.cpu_quota, Some(150));
    assert_eq!(p.memory_max, Some(2 << 30));
    assert_eq!(p.devices[0].read_bps, Some(4 << 20));
    assert_eq!(p.devices[0].write_iops, Some(100));
    for invalid in [
        "",
        "cpu-quota=20",
        "tasks-max=1,tasks-max=2",
        "memory-max=18446744073709551615GiB",
        "memory-high=2GiB,memory-max=1GiB",
        "io-weight=0",
        "read-bps=8:0:4MiB,read-bps=8:0:4096",
        "other=0",
    ] {
        assert!(invalid.parse::<Resources>().is_err(), "{invalid}");
    }
}
