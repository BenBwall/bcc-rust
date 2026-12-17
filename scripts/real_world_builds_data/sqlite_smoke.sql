-- A deterministic SQLite workload for real_world_builds.py: its output is
-- compared between the reference build and the build under test.
.headers on
.mode list
CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT, c REAL, d BLOB);
WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 2000)
INSERT INTO t SELECT i, printf('row%05d', i * 7919 % 2000), i * 1.5 / 7, randomblob(0) FROM n;
CREATE INDEX t_b ON t(b);
SELECT count(*), sum(a), total(c), min(b), max(b) FROM t;
SELECT a, b, round(c, 6) FROM t WHERE b BETWEEN 'row00100' AND 'row00110' ORDER BY b;
SELECT a % 7 AS k, count(*), group_concat(a % 13, ',') FROM t WHERE a < 60 GROUP BY k ORDER BY k;
SELECT a, sum(a) OVER (ORDER BY a ROWS BETWEEN 2 PRECEDING AND CURRENT ROW),
       rank() OVER (PARTITION BY a % 3 ORDER BY c DESC) FROM t WHERE a <= 12 ORDER BY a;
CREATE TABLE u(x, y);
CREATE TRIGGER tu AFTER INSERT ON u BEGIN UPDATE t SET b = upper(b) WHERE a = new.x; END;
INSERT INTO u VALUES (5, 'five'), (6, 'six');
SELECT t.a, t.b, u.y FROM t JOIN u ON t.a = u.x ORDER BY t.a;
BEGIN; SAVEPOINT s1; DELETE FROM t WHERE a > 1000; ROLLBACK TO s1; RELEASE s1; COMMIT;
SELECT count(*) FROM t;
SELECT 1e308 * 10, -1e308 * 10, 0.1 + 0.2, 1.0 / 3, 9223372036854775807 + 1, -9223372036854775808 / -1;
SELECT cast('12abc' AS INTEGER), cast(3.99 AS INTEGER), cast(-3.99 AS INTEGER), 7 / 2, 7 % -3, -7 % 3;
SELECT printf('%.17g|%e|%x|%5.2f|%-5s|%q', 1.0 / 7, 123456.789, 255, 3.14159, 'ab', 'it''s');
SELECT hex(zeroblob(4)), length('héllo'), lower('ÀB'), substr('abcdef', -3, 2), instr('banana', 'nan');
SELECT json_object('a', 1, 'b', json_array(1, 2.5, 'x', NULL)), json_extract('{"p":{"q":[3,4]}}', '$.p.q[1]');
SELECT strftime('%Y-%m-%d %H:%M:%S', 1700000000, 'unixepoch'), julianday('2000-01-01'), date('2024-02-28', '+1 day');
CREATE VIRTUAL TABLE f USING fts5(body);
INSERT INTO f VALUES ('the quick brown fox'), ('jumps over the lazy dog'), ('quick quick slow');
SELECT rowid, body FROM f WHERE f MATCH 'quick' ORDER BY rank;
CREATE TABLE r(id INTEGER PRIMARY KEY, minx, maxx);
CREATE VIRTUAL TABLE rt USING rtree(id, minx, maxx);
INSERT INTO rt VALUES (1, 0, 10), (2, 5, 15), (3, 20, 30);
SELECT id FROM rt WHERE minx <= 12 AND maxx >= 8 ORDER BY id;
WITH RECURSIVE fib(n, a, b) AS (SELECT 0, 0, 1 UNION ALL SELECT n + 1, b, a + b FROM fib WHERE n < 90)
SELECT n, a FROM fib WHERE n % 15 = 0;
ANALYZE; VACUUM;
PRAGMA integrity_check;
SELECT sqlite_compileoption_used('THREADSAFE=1'), typeof(1), typeof(1.0), typeof('x'), typeof(x'00'), typeof(NULL);
