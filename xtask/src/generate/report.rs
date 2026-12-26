//! What the command prints, and `large` checks: the sizes and the counts of the written
//! file.

/// What is unusual in one record. A broken record has no other mark: nothing
/// inside it can be read.
#[derive(Clone, Copy, Default)]
pub struct Marks {
    /// The line is cut and is not valid JSON.
    pub broken: bool,
    /// An event whose `user` has no `id`.
    pub missing_user_id: bool,
    /// An event whose `user.email` is not an address.
    pub bad_email: bool,
    /// An event whose `latency_ms` is a number written as text.
    pub latency_as_text: bool,
    /// An order whose `notes` are 20 to 240 sentences long.
    pub long_notes: bool,
}

/// The counts over all records of a file.
#[derive(Default)]
pub struct Tally {
    pub bytes: u64,
    pub records: u64,
    pub broken: u64,
    pub missing_user_id: u64,
    pub bad_email: u64,
    pub latency_as_text: u64,
    pub long_notes: u64,
}

impl Tally {
    /// Counts one record.
    pub fn add(&mut self, marks: Marks) {
        self.records += 1;
        self.broken += u64::from(marks.broken);
        self.missing_user_id += u64::from(marks.missing_user_id);
        self.bad_email += u64::from(marks.bad_email);
        self.latency_as_text += u64::from(marks.latency_as_text);
        self.long_notes += u64::from(marks.long_notes);
    }
}
