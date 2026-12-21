ALTER TABLE settings
ADD COLUMN ely_by_skins_in_game INTEGER NOT NULL DEFAULT FALSE CHECK (ely_by_skins_in_game IN (0, 1));
