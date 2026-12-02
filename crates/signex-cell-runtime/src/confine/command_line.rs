//! The command line and environment block `CreateProcessW` takes for the
//! worker in its AppContainer (#3215): built here from the
//! `std::process::Command` the runner made, since the worker is not
//! started through the standard library's spawn.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt as _;
use std::process::Command;

/// `text` as a NUL-ended wide string.
pub(super) fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

/// The NUL-ended command line of `command`: its program, then each
/// argument, quoted as the C runtime splits it back.
pub(super) fn command_line(command: &Command) -> std::io::Result<Vec<u16>> {
    let mut line = Vec::new();
    quote(command.get_program(), &mut line)?;
    for arg in command.get_args() {
        line.push(u16::from(b' '));
        quote(arg, &mut line)?;
    }
    line.push(0);
    Ok(line)
}

/// Append `arg` to a command line as the C runtime splits it back.
fn quote(arg: &OsStr, line: &mut Vec<u16>) -> std::io::Result<()> {
    let text: Vec<u16> = arg.encode_wide().collect();
    if text.contains(&0) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "an argument holds a NUL",
        ));
    }
    let [space, tab, quote_mark, backslash] = b" \t\"\\".map(u16::from);
    let plain = !text.is_empty()
        && !text
            .iter()
            .any(|&c| c == space || c == tab || c == quote_mark);
    if plain {
        line.extend(text);
        return Ok(());
    }
    line.push(quote_mark);
    let mut backslashes = 0usize;
    for c in text {
        if c == backslash {
            backslashes += 1;
        } else {
            if c == quote_mark {
                line.extend(std::iter::repeat_n(backslash, backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(c);
    }
    line.extend(std::iter::repeat_n(backslash, backslashes));
    line.push(quote_mark);
    Ok(())
}

/// The environment block of `command`, which starts from an empty one
/// (`env_clear`): `NAME=value` entries, sorted, each NUL-ended, and a
/// last NUL.
pub(super) fn environment(command: &Command) -> std::io::Result<Vec<u16>> {
    let mut entries: Vec<(Vec<u16>, Vec<u16>)> = command
        .get_envs()
        .filter_map(|(name, value)| {
            Some((name.encode_wide().collect(), value?.encode_wide().collect()))
        })
        .collect();
    entries.sort_by_key(|(name, _)| String::from_utf16_lossy(name).to_uppercase());
    let mut block = Vec::new();
    for (name, value) in entries {
        if name.is_empty()
            || name.contains(&0)
            || value.contains(&0)
            || name.contains(&u16::from(b'='))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "an environment entry holds a NUL or a bad name",
            ));
        }
        block.extend(name);
        block.push(u16::from(b'='));
        block.extend(value);
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "builds commands to read back, never starts one"
)]
mod tests {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

    use super::*;

    /// `line` split back as the worker's C runtime splits it.
    fn split(line: &[u16]) -> Vec<OsString> {
        let mut count = 0i32;
        // SAFETY: `line` is NUL-ended; the array is freed with LocalFree.
        let array = unsafe { CommandLineToArgvW(line.as_ptr(), &raw mut count) };
        assert!(!array.is_null(), "{}", std::io::Error::last_os_error());
        let mut args = Vec::new();
        for index in 0..usize::try_from(count).unwrap() {
            // SAFETY: `count` NUL-ended strings, alive until LocalFree.
            let arg = unsafe { *array.add(index) };
            let mut length = 0usize;
            // SAFETY: read up to and not past the string's NUL.
            while unsafe { *arg.add(length) } != 0 {
                length += 1;
            }
            // SAFETY: `length` units before the NUL.
            let units = unsafe { std::slice::from_raw_parts(arg, length) };
            args.push(OsString::from_wide(units));
        }
        // SAFETY: the array came from CommandLineToArgvW, freed once.
        unsafe { LocalFree(array.cast()) };
        args
    }

    /// Review of #3215, item 5: every argument comes back as it was given:
    /// empty ones, spaces, tabs, quotes, and backslashes before a quote or
    /// at the end.
    #[test]
    fn each_argument_comes_back_as_given() {
        let args = [
            "",
            "plain",
            "two words",
            "tab\there",
            "say \"hi\"",
            r"C:\Program Files\Signex\",
            r"ends\\",
            r#"slash\"quote"#,
            r#"\\"\\"#,
            "\"",
            r"\\?\C:\p\notebook",
        ];
        let mut command = Command::new(r"C:\rt\python-runtime\signex-cell-worker.exe");
        command.args(args);
        let line = command_line(&command).unwrap();
        let back = split(&line);
        assert_eq!(back[0], OsString::from(command.get_program()));
        let given: Vec<OsString> = args.iter().map(OsString::from).collect();
        assert_eq!(back[1..], given[..]);
    }

    #[test]
    fn an_argument_with_a_nul_is_refused() {
        let mut command = Command::new("worker.exe");
        command.arg("a\0b");
        assert!(command_line(&command).is_err());
    }

    fn block_of(pairs: &[(&str, &str)]) -> std::io::Result<String> {
        let mut command = Command::new("worker.exe");
        command.env_clear();
        for (name, value) in pairs {
            command.env(name, value);
        }
        environment(&command).map(|block| String::from_utf16(&block).unwrap())
    }

    /// Review of #3215, item 5: the block is sorted by name without case,
    /// each entry NUL-ended and the block ended by one more NUL; an empty
    /// one is two NULs.
    #[test]
    fn the_environment_block_is_sorted_and_ended() {
        assert_eq!(block_of(&[]).unwrap(), "\0\0");
        assert_eq!(
            block_of(&[("b", "2"), ("A", "1"), ("PYTHONHOME", r"C:\rt")]).unwrap(),
            "A=1\0b=2\0PYTHONHOME=C:\\rt\0\0"
        );
        assert_eq!(block_of(&[("K", "x=y")]).unwrap(), "K=x=y\0\0");
    }

    /// A name with `=` or a NUL, or a value with a NUL, would split into
    /// other entries: refused.
    #[test]
    fn a_bad_environment_entry_is_refused() {
        assert!(block_of(&[("A=B", "1")]).is_err());
        assert!(block_of(&[("A", "1\0B=2")]).is_err());
    }
}
