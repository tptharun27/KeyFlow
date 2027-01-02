"""Replay the Rust worker's actions in isolated browser editors, without OS input."""
import difflib
import json
from pathlib import Path
import sys
from playwright.sync_api import sync_playwright

MODULES = Path("target/editor-check/node_modules").resolve()
ACE = MODULES / "ace-builds/src-noconflict"


def setup(page, name):
    def route(request):
        path = (MODULES / request.request.url.split("/", 3)[-1]).resolve()
        if path.is_relative_to(MODULES) and path.is_file():
            request.fulfill(path=path)
        else:
            request.abort()

    page.route("**/*", route)
    page.set_content('<div id="editor" style="width:900px;height:640px"></div>')
    if name == "Ace":
        for lib in ["ace", "mode-python", "ext-language_tools"]:
            page.add_script_tag(path=ACE / (lib + ".js"))
        page.evaluate("""() => {
            window.ed = ace.edit("editor", {mode:"ace/mode/python",
                enableBasicAutocompletion:true, enableLiveAutocompletion:true,
                useWorker:false, tabSize:4, useSoftTabs:true});
            ed.completers = [{getCompletions(e,s,p,prefix,cb) {
                cb(null,[{caption:"float_value",value:"float_value",score:100}])
            }}];
            window.suggest = () => ed.execCommand("startAutocomplete");
        }""")
    else:
        page.add_script_tag(path=MODULES / "monaco-editor/min/vs/loader.js")
        page.evaluate("""() => {
            require.config({paths:{vs:"https://editor.test/monaco-editor/min/vs"}});
            require(["vs/editor/editor.main"], () => {
                window.ed = monaco.editor.create(document.getElementById("editor"),{
                    language:"python", autoIndent:"full", autoClosingBrackets:"always",
                    autoClosingQuotes:"always", tabSize:4, insertSpaces:true,
                    quickSuggestions:true, acceptSuggestionOnEnter:"on"});
                monaco.languages.registerCompletionItemProvider("python",{
                    provideCompletionItems: () => ({suggestions:[{
                        label:"float_value",insertText:"float_value",
                        kind:monaco.languages.CompletionItemKind.Field
                    }]})
                });
                window.suggest = () => ed.trigger("test","editor.action.triggerSuggest",{});
            });
        }""")
        page.wait_for_function("!!window.ed")
        page.wait_for_timeout(500)
    return ".ace_autocomplete" if name == "Ace" else ".suggest-widget.visible"


def replay(page, selector, actions, broken=False, unicode_input=False):
    page.evaluate("() => {ed.setValue(''); ed.focus()}")
    steps = iter(actions)
    for key, ms in steps:
        if key == "Space" and page.evaluate("ed.getValue().endsWith('float')"):
            page.evaluate("suggest()")
            page.locator(selector).first.wait_for(state="visible", timeout=3000)
            if broken:
                assert next(steps)[0] == "Backspace"
                continue
        if len(key) == 1 and unicode_input:
            page.keyboard.insert_text(key)
        elif len(key) == 1:
            page.keyboard.type(key)
        else:
            page.keyboard.press(key)
        page.wait_for_timeout(ms)
    return page.evaluate("ed.getValue()").replace("\r\n", "\n")


def main(cases):
    with sync_playwright() as pw:
        browser = pw.chromium.launch(channel="msedge", headless=True)
        for name in ("Ace", "Monaco"):
            page = browser.new_page()
            selector = setup(page, name)
            old = replay(page, selector, cases[1][1], broken=True)
            print(name, "without dismissal", repr(old), flush=True)
            assert old != cases[1][0], "Test failed to reproduce consumed Enter"
            page.evaluate("""async () => {
                window.escapeCount = 0;
                document.addEventListener("keydown", e => {
                    if (e.key === "Escape") window.escapeCount++;
                }, true);
                await document.documentElement.requestFullscreen();
            }""")
            assert page.evaluate("!!document.fullscreenElement")
            for source, actions in cases:
                expected = "\n".join(line.replace("\t", "    ") if line.strip() else ""
                                     for line in source.split("\n"))
                for unicode_input in (False, True):
                    actual = replay(page, selector, actions, unicode_input=unicode_input)
                    assert page.evaluate("!!document.fullscreenElement && escapeCount === 0"), name
                    assert actual == expected, (name, unicode_input, list(
                        difflib.ndiff(expected.split("\n"), actual.split("\n"))))
            print(name, "all fullscreen fixtures matched", flush=True)
            page.evaluate("document.exitFullscreen()")
            assert replay(page, selector, cases[1][1]) == cases[1][0]
            page.close()
        browser.close()


if __name__ == "__main__":
    main(json.load(sys.stdin))
