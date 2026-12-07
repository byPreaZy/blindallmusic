-- Special rounds: ~1 in 4 rounds draw a modifier (double points,
-- lightning intro, sprint) announced dramatically on the TV. Pro-gated
-- room option, the modifier is persisted per round so a server restart
-- mid-round keeps consistent timing and scoring.
ALTER TABLE rooms ADD COLUMN special_rounds boolean NOT NULL DEFAULT false;
ALTER TABLE rounds ADD COLUMN modifier text NULL;
