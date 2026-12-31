"""Dependency-free checks against the real migration, fixtures and build inputs."""
from pathlib import Path
import json
import sqlite3
import tempfile
import tomllib
import unittest
import xml.etree.ElementTree as ET
import base64
import struct
import zlib
import re

ROOT = Path(__file__).resolve().parents[1]
def sample(name):
    return json.loads((ROOT / "samples" / (name + ".json")).read_text())

def png(data, tag):
    def chunk(name, payload):
        return (struct.pack(">I",len(payload)) + name + payload +
                struct.pack(">I",zlib.crc32(name + payload)))
    return (b"\x89PNG\r\n\x1a\n" +
            chunk(b"IHDR",struct.pack(">IIBBBBB",1,1,8,2,0,0,0)) +
            chunk(b"tEXt",tag+b"\0"+base64.b64encode(json.dumps(data).encode())) +
            chunk(b"IDAT",zlib.compress(b"\x00\x17\x60\x54")) + chunk(b"IEND",b""))

class Storage(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name) / "test.db"
        self.db = sqlite3.connect(self.path)
        self.addCleanup(self.db.close)
        self.db.execute("PRAGMA foreign_keys=ON")
        self.db.executescript((ROOT/"migrations/001.sql").read_text())
        for save in ["a","b"]:
            self.db.execute("INSERT INTO saves VALUES(?,1,'{}',unixepoch())",(save,))
        self.db.commit()

    def test_fts_chinese_scoped(self):
        for id in ["a","b"]:
            self.db.execute("INSERT INTO recall VALUES(?,?,'钥 匙 铜')",(id,"source-"+id))
        hits = self.db.execute("SELECT source FROM recall WHERE save_id=? AND recall MATCH ? ORDER BY rank LIMIT 100",
                               ("a",'"钥" OR "匙"')).fetchall()
        self.assertEqual(hits,[("source-a",)])
        self.db.execute("DELETE FROM recall WHERE save_id='a'")
        self.assertEqual(self.db.execute("SELECT save_id FROM recall").fetchall(),[("b",)])

    def test_stale_write_and_restart(self):
        sql = "UPDATE saves SET revision=?,body=?,updated=unixepoch() WHERE id=? AND revision=?"
        self.assertEqual(self.db.execute(sql,(2,'{"key":true}',"a",1)).rowcount,1)
        self.assertEqual(self.db.execute(sql,(2,'{}',"a",1)).rowcount,0)
        self.db.commit()
        again = sqlite3.connect(self.path)
        self.addCleanup(again.close)
        self.assertEqual(again.execute("PRAGMA user_version").fetchone(),(1,))
        self.assertEqual(again.execute("SELECT body FROM saves WHERE id='a'").fetchone(),('{"key":true}',))
        self.assertEqual(again.execute("PRAGMA integrity_check").fetchone(),("ok",))

    def test_atomic_restore_failure(self):
        with self.assertRaises(sqlite3.IntegrityError), self.db:
            self.db.execute("DELETE FROM saves")
            self.db.execute("INSERT INTO library VALUES('x','card','invalid')")
        self.assertEqual(self.db.execute("SELECT count(*) FROM saves").fetchone(),(2,))

    def test_search_upgrade_and_cleanup(self):
        turns = [{"id":"one","choices":["铜钥匙留在灯塔","不在此处"],"selected":0,"hidden":False},
                 {"id":"two","choices":["铜钥匙不可见"],"selected":0,"hidden":True}]
        self.db.execute("UPDATE saves SET body=? WHERE id='a'",(json.dumps({"turns":turns}),))
        self.db.executescript((ROOT/"migrations/002.sql").read_text())
        self.assertEqual(self.db.execute("PRAGMA user_version").fetchone(),(2,))
        sql=(ROOT/"src/search.sql").read_text()
        self.assertEqual(self.db.execute(sql,('"铜钥匙"',)).fetchall(),[("a","one","铜钥匙留在灯塔")])
        self.assertEqual(self.db.execute(sql,('"不在此处"',)).fetchall(),[])
        self.db.execute("DELETE FROM saves WHERE id='a'")
        self.assertEqual(self.db.execute("SELECT count(*) FROM story_search").fetchone(),(0,))

    def test_snapshot_cascade(self):
        self.db.execute("INSERT INTO events(save_id,revision,action,payload) VALUES('a',1,'create','[]')")
        self.db.execute("INSERT INTO snapshots VALUES('a',1,'{}')")
        with self.assertRaises(sqlite3.IntegrityError):
            self.db.execute("INSERT INTO snapshots VALUES('a',1,'{}')")
        self.db.execute("DELETE FROM saves WHERE id='a'")
        for table in ["events","snapshots"]:
            self.assertEqual(self.db.execute("SELECT count(*) FROM "+table).fetchone(),(0,))

class Project(unittest.TestCase):
    def test_assets(self):
        for p in (ROOT/"samples").glob("*.json"):
            self.assertIsInstance(json.loads(p.read_text()),dict)
        for name,tag in [("card",b"ccv3"),("v2",b"chara")]:
            self.assertEqual((ROOT/"tests"/(name+".png")).read_bytes(),png(sample(name),tag))
        ext=sample("card")["data"]["extensions"]["native_tavern"]
        self.assertEqual(ext["initial"]["facts"]["幕后"]["known"],[])
        self.assertTrue(set(ext["managed"]).issubset(ext["variables"]))
        self.assertTrue(all(r["stage"] in {"input","output","display","context"} for r in sample("preset")["regex"]))

    def test_manifest_and_resources(self):
        android=ROOT/"android/app/src/main"
        for path in android.rglob("*.xml"):
            ET.parse(path)
        manifest=ET.parse(android/"AndroidManifest.xml")
        attr="{http://schemas.android.com/apk/res/android}"
        app=manifest.find("application")
        self.assertEqual(app.get(attr+"allowBackup"),"false")
        self.assertEqual(app.get(attr+"usesCleartextTraffic"),"false")
        self.assertEqual([p.get(attr+"name") for p in manifest.findall("uses-permission")],["android.permission.INTERNET"])
        resources={node.get("name") for node in ET.parse(android/"res/values/strings.xml").findall("string")}
        for path in android.rglob("*.kt"):
            self.assertFalse(set(re.findall(r'R\.string\.(\w+)',path.read_text()))-resources)

    def test_document_links(self):
        for path in ROOT.rglob("*.md"):
            if "target" in path.parts or "build" in path.parts:
                continue
            for link in re.findall(r"\]\(([^)]+)\)",path.read_text()):
                if not link.startswith(("https://","http://","#")):
                    self.assertTrue((path.parent/link.split("#")[0]).is_file(),link)

    def test_build_interfaces(self):
        app = ROOT/"android/app/src/main/java/org/nativetavern/app"
        kotlin = (app/"TavernModel.kt").read_text()
        core = (ROOT/"src/lib.rs").read_text()
        cfg = tomllib.loads((ROOT/"uniffi.toml").read_text())
        self.assertIn('import '+cfg["bindings"]["kotlin"]["package_name"]+'.Tavern',kotlin)
        for method in set(re.findall(r"\bcore\.(\w+)\(",kotlin)):
            self.assertIn("pub fn "+method+"(",core)
        for name in ["card","book","persona","preset"]:
            self.assertTrue((ROOT/"samples"/(name+".json")).is_file())
        self.assertTrue((ROOT/"android/app/src/main/assets/helper.js").is_file())

    def test_version_and_license(self):
        manifest=tomllib.loads((ROOT/"Cargo.toml").read_text())
        self.assertEqual(manifest["package"]["license"],"GPL-3.0-or-later")
        self.assertIn("GNU GENERAL PUBLIC LICENSE",(ROOT/"LICENSE").read_text())
        gradle=(ROOT/"android/app/build.gradle.kts").read_text()
        self.assertIn('rootProject.file("Cargo.toml")',gradle)
        self.assertIn("minSdk = 28",gradle)

if __name__ == "__main__":
    unittest.main(verbosity=2)
