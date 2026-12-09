-- Private original input. Its immutable Actor Input fact owns the ordered descriptors.
CREATE TABLE web_input_parts (
    receipt INTEGER NOT NULL REFERENCES web_requests(seq),
    position INTEGER NOT NULL CHECK(position BETWEEN 0 AND 31),
    content BLOB NOT NULL CHECK(typeof(content)='blob' AND length(content) BETWEEN 1 AND 33554432),
    PRIMARY KEY(receipt,position)
) WITHOUT ROWID;
CREATE TRIGGER web_input_parts_immutable_update BEFORE UPDATE ON web_input_parts
BEGIN SELECT RAISE(ABORT,'web input parts are immutable'); END;
CREATE TRIGGER web_input_parts_immutable_delete BEFORE DELETE ON web_input_parts
BEGIN SELECT RAISE(ABORT,'web input parts are immutable'); END;
