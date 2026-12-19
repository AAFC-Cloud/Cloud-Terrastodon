use crate::notebook_permissions_sort_column::NotebookPermissionsSortColumn;

/// Active sort column and direction for the Notebook Permissions blade table.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub(crate) struct NotebookPermissionsSort {
    pub column: NotebookPermissionsSortColumn,
    pub ascending: bool,
}

impl Default for NotebookPermissionsSort {
    fn default() -> Self {
        Self {
            column: NotebookPermissionsSortColumn::Effect,
            ascending: true,
        }
    }
}

impl NotebookPermissionsSort {
    pub fn toggle(&mut self, column: NotebookPermissionsSortColumn) {
        if self.column == column {
            self.ascending = !self.ascending;
        } else {
            self.column = column;
            self.ascending = true;
        }
    }
}
