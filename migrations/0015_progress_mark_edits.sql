-- Ticket 85: the newest edit stamp the item had when the mark was recorded, as Gitea's `updated_at` text: an edit of the issue body, or of an existing comment,
-- adds no timeline event, so it wakes the item when something stamped after this is by someone other than the Agent. Empty for a mark from before: it ignores edits.
alter table progress_marks add column edited text not null default '';
