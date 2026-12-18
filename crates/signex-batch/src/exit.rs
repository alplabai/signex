//! The process exit codes of `signex-batch`.

/// How a run ended. The numbers are the contract CI scripts test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitStatus {
    /// Nothing to report: no unwaived finding at or above the threshold.
    Clean = 0,
    /// Unwaived ERC findings at or above `--fail-on`, an export refused, or
    /// an `erc` or `bom` result with a gap (`gaps.rs`).
    Failed = 1,
    /// A usage error or an unreadable project.
    Usage = 2,
}

impl ExitStatus {
    /// The code handed to the operating system.
    pub const fn code(self) -> u8 {
        self as u8
    }
}

#[cfg(test)]
mod tests {
    use super::ExitStatus;

    #[test]
    fn exit_codes_are_zero_one_two() {
        assert_eq!(ExitStatus::Clean.code(), 0);
        assert_eq!(ExitStatus::Failed.code(), 1);
        assert_eq!(ExitStatus::Usage.code(), 2);
    }
}
