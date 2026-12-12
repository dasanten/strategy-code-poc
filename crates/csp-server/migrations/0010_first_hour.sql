ALTER TABLE `users` ADD `first_hour_done` text DEFAULT '' NOT NULL;--> statement-breakpoint
ALTER TABLE `users` ADD `first_hour_hidden` integer DEFAULT false NOT NULL;
