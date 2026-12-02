-- Provider colors of projects and clients, as `#rrggbb`.
ALTER TABLE clients ADD COLUMN color TEXT;
ALTER TABLE projects ADD COLUMN color TEXT;
