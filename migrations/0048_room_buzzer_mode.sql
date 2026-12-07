-- Buzzer mode: players buzz instead of typing, first buzz locks the track,
-- the host validates the oral answer. Soiree/bar differentiator.
ALTER TABLE rooms ADD COLUMN buzzer_mode boolean NOT NULL DEFAULT false;
