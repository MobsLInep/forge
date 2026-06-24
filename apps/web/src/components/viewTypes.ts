/** Which inline editor (if any) is open, and on which issue. Shared by the list
 *  and board so a keyboard shortcut can open the right editor on any view. */
export type EditField = 'status' | 'priority' | 'assignee';
export type EditTarget = { id: string; field: EditField } | null;

export type SortKey = 'manual' | 'priority' | 'status' | 'updated' | 'title';
