"""Run after pnpm build with Python Playwright and Edge. No real IPC or external requests."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from urllib.parse import parse_qs, urlsplit

from playwright.sync_api import sync_playwright, expect


class Handler(SimpleHTTPRequestHandler):
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".js": "application/javascript"}

    def log_message(self, *args):
        pass


server = ThreadingHTTPServer(("127.0.0.1", 0), partial(Handler, directory="dist"))
Thread(target=server.serve_forever, daemon=True).start()
with sync_playwright() as playwright:
    browser = playwright.chromium.launch(channel="msedge", headless=True)
    page = browser.new_page(viewport={"width": 840, "height": 560})
    page.set_default_timeout(4000)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.add_init_script("""
    window.isTauri = true;
    window.handlers = [];
    window.calls = [];
    Object.defineProperty(window, "speechSynthesis", {value:{
      getVoices:()=>[{lang:"en-US",localService:true}],
      speak:s=>calls.push({speech:s.text}), cancel:()=>{}
    }});
    window.SpeechSynthesisUtterance=class{constructor(text){this.text=text}};
    window.__TAURI_INTERNALS__={
      metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},
      transformCallback:fn=>handlers.push(fn)-1,unregisterCallback:()=>{},
      invoke:async(cmd,args)=>{
        if(cmd==="plugin:event|listen"&&args.event==="flinx://quick-action") window.quick=handlers[args.handler];
        if(cmd==="plugin:event|listen")return 2;
        if(cmd==="plugin:window|is_maximized")return false;
        if(cmd==="get_app_status")return {db:{}};
        if(cmd==="launcher_query"){
          const item={name:"demo.exe",process_name:"demo.exe",pid:12345,memory_mb:5,matched_indices:[],title:"Demo Window",hwnd:42};
          return {utilities:[],projects:[],ide_projects:[],bookmarks:[],apps:[],files:[],snippets:[],system_commands:[],
            processes:args.query==="ps"?[item]:[],windows:args.query==="w demo"?[item]:[],
            ports:args.query===":8765"?[{...item,protocol:"TCP",port:8765,local_addr:"localhost"}]:[]};
        }
        if(cmd==="tool_clipboard_text")return "select a,b from t where a=1";
        if(cmd==="detect_transforms"||cmd==="get_script_presets"||cmd.startsWith("list_"))return [];
        if(["kill_port_process","open_url","copy_qr_image"].includes(cmd))calls.push({cmd,...args});
      }
    };
    window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:()=>{}};
    """)
    page.goto("http://127.0.0.1:" + str(server.server_port))
    q = page.locator('input[placeholder*="搜索应用"]')
    editor = page.get_by_label("操作文本")
    dialog = page.get_by_role("dialog")
    button = lambda name: dialog.get_by_role("button", name=name, exact=True)
    last = lambda: page.evaluate("calls.at(-1)")

    def launch(command):
        q.fill(command)
        q.press("Enter")
        editor.wait_for()

    def close():
        page.keyboard.press("Escape")
        dialog.wait_for(state="hidden")

    try:
        q.fill("ps")
        page.get_by_text("demo.exe", exact=True).first.wait_for()
        q.press("Enter")
        expect(button("取消")).to_be_focused()
        page.keyboard.press("Enter")
        dialog.wait_for(state="hidden")
        q.fill(":8765")
        page.get_by_text("本地监听端口", exact=True).first.wait_for()
        q.press("Enter")
        expect(dialog).to_contain_text("8765")
        close()
        q.fill("w demo")
        page.get_by_text("Demo Window", exact=True).first.click(button="right")
        page.get_by_text("强制结束进程",exact=False).first.click()
        expect(dialog).to_contain_text("demo.exe")
        assert not page.evaluate("calls.length")
        button("结束进程").click()
        assert page.evaluate("calls")==[{"cmd":"kill_port_process","pid":12345,"expectedName":"demo.exe"}]
        launch("sql")
        button("读取剪贴板").click()
        button("格式化").click()
        expect(editor).to_have_value("SELECT\n  a,\n  b\nFROM\n  t\nWHERE\n  a = 1")
        close()
        launch("regex")
        editor.fill("ABC123 xyz")
        pattern = page.get_by_label("正则表达式", exact=True)
        pattern.fill(r"\d+")
        expect(dialog).to_contain_text('[3] "123"')
        pattern.fill("[")
        expect(dialog).to_contain_text("SyntaxError")
        close()
        launch("json 校验")
        editor.fill('{"a":1}')
        expect(dialog).to_contain_text("JSON 有效")
        editor.fill('{"a":}')
        expect(dialog).to_contain_text("SyntaxError")
        close()
        launch("qr")
        editor.fill("https://example.org/中文?a=1&b=2")
        button("复制二维码").click()
        assert last()["png"].startswith("iVBOR")
        assert page.locator("canvas").evaluate("c=>c.getContext('2d').getImageData(0,0,c.width,c.height).data.some(v=>v===0)")
        page.screenshot(path="target/quick-qr.png")
        close()
        q.fill("https://example.org/flinx")
        q.press("Enter")
        assert last()["url"] == "https://example.org/flinx"
        page.evaluate("quick({payload:['selection','Hello & Flinx']})")
        button("朗读").click()
        assert last()["speech"] == "Hello & Flinx"
        button("停止").click()
        button("译为中文").click()
        assert parse_qs(urlsplit(last()["url"]).query)["text"] == ["Hello & Flinx"]
        button("网页搜索").click()
        assert parse_qs(urlsplit(last()["url"]).query)["q"] == ["Hello & Flinx"]
        editor.fill("javascript:alert(1)")
        expect(button("打开链接")).to_have_count(0)
        editor.fill("example.org")
        button("打开链接").click()
        assert last()["url"]=="https://example.org/"
        assert not errors, errors
        print("PASS process confirmation, SQL, regex, JSON, QR, links, translation, search and speech")
    finally:
        page.screenshot(path="target/quick-check.png")
        print(errors)
        browser.close()
        server.shutdown()
