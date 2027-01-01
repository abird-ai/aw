#![cfg(target_os = "linux")]
use aw_resources::ResourceDomain;
use std::{fs, process::Command};

#[test]
#[ignore = "requires a private delegated unit, DelegateSubgroup=aw-owner and AW_BASH"]
fn delegated_tree() -> std::io::Result<()> {
    // Migration is allowed into an already full cgroup. Refuse before exec.
    let one = ResourceDomain::new("tasks-max=1".parse()?);
    let shell = || Command::new(std::env::var_os("AW_BASH").unwrap());
    let mut first = shell();
    first
        .arg("-c")
        .arg("read -r line || :")
        .stdin(std::process::Stdio::piped());
    let _guard = one.bind(&mut first)?;
    let mut live = first.spawn()?;
    let mut second = shell();
    second.arg("-c").arg("exit 42");
    let _second = one.child("cpu-weight=50".parse()?).bind(&mut second)?;
    let result = second.status();
    drop(live.stdin.take());
    assert!(live.wait()?.success());
    assert_eq!(result.unwrap_err().raw_os_error(), Some(libc::EAGAIN));

    let mut limits=String::from("memory-high=128MiB,memory-max=256MiB,swap-max=0,cpu-quota=50%,cpu-weight=80,io-weight=90,tasks-max=4");
    let device = std::env::var("AW_TEST_IO_DEVICE").ok();
    if let Some(id) = &device {
        limits.push_str(&format!(",read-bps={id}:20MiB,write-iops={id}:60"));
    }
    let root = ResourceDomain::new(limits.parse()?);
    let child = root.child("cpu-quota=20%".parse()?);
    let mut cmd = Command::new(std::env::var_os("AW_BASH").unwrap());
    cmd.env_clear().arg("-c").arg(
        r#"
        set -eu
        IFS=: read -r id controllers group < /proc/self/cgroup
        dir=/sys/fs/cgroup$group
        test "$(<"$dir"/../cpu.max)" = '20000 100000'
        test "$(<"$dir"/../../memory.max)" = 268435456
        test "$(<"$dir"/../../pids.max)" = 4
        if { : >> "$dir"/../../memory.max; } 2>/dev/null; then exit 42; fi
        if { : >> "$dir"/../../../aw-owner/cgroup.procs; } 2>/dev/null; then exit 43; fi
        printf '%s\n' "$dir"
    "#,
    );
    let leaf = child.bind(&mut cmd)?;
    let out = cmd.output()?;
    assert!(out.status.success(), "{:?}", out);
    let path = String::from_utf8(out.stdout).unwrap();
    let dir = std::path::Path::new(path.trim());
    assert!(dir.exists());
    assert!(!leaf.populated()?);
    if let Some(id) = device {
        let io = fs::read_to_string(dir.join("../../io.max"))?;
        assert!(
            io.lines().any(|line| line.starts_with(&format!("{id} "))
                && line.contains("rbps=20971520")
                && line.contains("wiops=60")),
            "{io}"
        );
    }
    assert!(root.usage()?.cpu_usec > 0);
    assert_eq!(root.usage()?.tasks, Some(0));
    assert_eq!(root.usage()?.oom_kills, Some(0));
    assert_eq!(
        fs::read_to_string(dir.join("../../io.weight"))?.trim(),
        "default 90"
    );
    drop((cmd, leaf, child, root));
    assert!(!dir.parent().unwrap().parent().unwrap().exists());
    Ok(())
}
