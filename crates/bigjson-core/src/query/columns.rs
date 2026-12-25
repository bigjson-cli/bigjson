//! The columns of a table, which the text of a query tells (Queries reference, "Tables").

use super::{Query, QueryError};

/// A column of a table: the names that lead to its value in an output.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableColumn {
    /// At least one.
    pub path: Vec<String>,
}

impl TableColumn {
    /// The name in the first line: the names with a dot between them.
    #[must_use]
    pub fn name(&self) -> String {
        self.path.join(".")
    }
}

impl Query {
    /// The columns that the text tells (Queries reference, "Tables").
    ///
    /// # Errors
    ///
    /// The text tells none, or two with one name.
    pub fn columns(&self) -> Result<Vec<TableColumn>, QueryError> {
        Err(QueryError::not_yet())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_has_all_its_names() {
        for (path, name) in [
            (&["id"][..], "id"),
            (&["who", "id"], "who.id"),
            (&["a.b", ""], "a.b."),
        ] {
            let path = path.iter().map(|&name| name.to_owned()).collect();
            assert_eq!(TableColumn { path }.name(), name);
        }
    }
}
