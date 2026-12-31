"""Generate a local-only sandbox harness using the same helper and sample as Android."""
import json
import tempfile
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
helper = (root/"android/app/src/main/assets/helper.js").read_text()
ext = json.loads((root/"samples/card.json").read_text())["data"]["extensions"]["native_tavern"]
state = json.dumps({"variables":ext["variables"],"messages":[]},ensure_ascii=False)
csp = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'; worker-src 'none'"
panel = ('<meta charset=utf-8><meta http-equiv="Content-Security-Policy" content="'+csp+'">'
         '<script>window.__state='+state+';'+helper+'</script>'+ext["html"]+
         """<script>
            window.addEventListener("DOMContentLoaded", () => {
                if (document.querySelector("#lamp").textContent !== "灯亮着") return;
                const buttons = document.querySelectorAll("button");
                buttons[0].click();
                buttons[1].click();
            });
         </script>""")
page = """<!doctype html><meta charset=utf-8>
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-src 'self' about:; base-uri 'none'; form-action 'none'">
<style>body{background:#bb0000} iframe{height:300px;width:360px;border:0}</style>
<iframe sandbox="allow-scripts"></iframe>
<script>
const frame=document.querySelector("iframe");
let patched=false;
window.onmessage=e=>{
    if(e.source!==frame.contentWindow||e.origin!=="null"||typeof e.data!=="string") return;
    const command=JSON.parse(e.data);
    if(command.action==="patch" && command.patch[0].path==="/灯火" && command.patch[0].value===0) patched=true;
    if(patched && command.action==="draft" && command.text.includes("钥匙")) document.body.style.background="#008840";
};
frame.srcdoc=""" + json.dumps(panel,ensure_ascii=False).replace("<","\\u003c") + ";</script>"
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    (path/"panel.html").write_text(page)
    (path/"profile").mkdir()
    subprocess.run(["firefox","--headless","--no-remote","--profile",str(path/"profile"),
                    "--screenshot",str(path/"shot.png"),"--window-size","480,360",
                    (path/"panel.html").as_uri()],check=True,timeout=120)
    import gi
    gi.require_version("GdkPixbuf","2.0")
    from gi.repository import GdkPixbuf
    bitmap=GdkPixbuf.Pixbuf.new_from_file(str(path/"shot.png"))
    assert bitmap.get_pixels()[:3] == b"\x00\x88\x40", "sandbox did not receive both valid commands"
    print("Firefox panel: isolated frame rendered and sent variable and draft actions")
