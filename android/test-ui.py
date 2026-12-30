"""Uses the app on an emulator the way a person does, with pretend accounts. It never touches Cloudflare.

    python android/test-ui.py app-trial.apk [part ...]

Parts: records health pages several accounts looks. All of them when none is given. Pictures go to android/pictures.
Works on a screen with nothing else open: ANDROID_SERIAL picks the emulator when there are several.
"""
import os
import re
import subprocess
import sys
import time
from pathlib import Path
from xml.etree import ElementTree

APP = "tools.opsdesk.ns.test"
PICTURES = Path(__file__).parent / "pictures"
SDK = os.environ.get("ANDROID_HOME", "")
ADB = str(Path(SDK, "platform-tools", "adb")) if SDK else "adb"
problems = []
began = time.time()


def adb(*args, check=True):
    done = subprocess.run([ADB, *args], capture_output=True, timeout=120)
    if check and done.returncode:
        raise SystemExit(f"adb {' '.join(args)}: {(done.stderr or done.stdout).decode(errors='replace')}")
    return done.stdout


def shell(command, check=True):
    return adb("shell", command, check=check).decode(errors="replace")


class Node:
    def __init__(self, attributes, depth):
        self.depth = depth
        self.text, self.name = attributes.get("text", ""), attributes.get("content-desc", "")
        self.left, self.top, self.right, self.bottom = map(int, re.findall(r"-?\d+", attributes["bounds"]))
        self.clickable, self.enabled = attributes["clickable"] == "true", attributes["enabled"] == "true"
        self.checked, self.selected = attributes["checked"] == "true", attributes["selected"] == "true"
        self.box = attributes["class"].endswith("EditText")

    def says(self, words, exact):
        return any(v == words if exact else words in v for v in (self.text, self.name))


def screen():
    for _ in range(20):
        dump = adb("exec-out", "uiautomator", "dump", "/dev/tty", check=False).decode(errors="replace")
        if "</hierarchy>" in dump:  # it refuses while something is moving
            break
        time.sleep(0.3)
    nodes = []

    def walk(element, depth):
        for child in element:
            nodes.append(Node(child.attrib, depth))
            walk(child, depth + 1)

    walk(ElementTree.fromstring(dump[dump.index("<hierarchy"):dump.index("</hierarchy>") + 12]), 0)
    return nodes


def look(words, nodes=None, exact=False):
    nodes = nodes or screen()
    shown = [n for n in nodes if n.right > n.left and n.bottom > n.top]
    return next((n for n in shown if n.says(words, True)), None) or (None if exact else next((n for n in shown if n.says(words, False)), None))


def see(words, seconds=15, exact=False):
    """Waits until something is on the screen."""
    end = time.time() + seconds
    while True:
        nodes = screen()
        if found := look(words, nodes, exact):
            return found
        if time.time() > end:
            picture("failed")
            raise SystemExit(f"FAILED: {words!r} is not on the screen. There is: " + " | ".join(dict.fromkeys(n.text or n.name for n in nodes if n.text or n.name)))


def gone(words, seconds=10):
    end = time.time() + seconds
    while look(words):
        if time.time() > end:
            picture("failed")
            raise SystemExit(f"FAILED: {words!r} is still on the screen.")


def touch(node):
    shell(f"input tap {(node.left + node.right) // 2} {(node.top + node.bottom) // 2}")
    time.sleep(0.4)


def tap(words, exact=False):
    touch(see(words, exact=exact))


def scroll_to(words, exact=False):
    for _ in range(14):
        nodes = screen()
        bottom = max(n.bottom for n in nodes)
        found = look(words, nodes, exact)
        if found and found.bottom < bottom * 0.93:
            return found
        shell(f"input swipe {nodes[0].right // 2} {int(bottom * 0.75)} {nodes[0].right // 2} {int(bottom * 0.4)} 250")
        time.sleep(0.5)
    picture("failed")
    raise SystemExit(f"FAILED: {words!r} is nowhere on the page.")


def type_into(name, text):
    """Replaces what is in a box."""
    box = scroll_to(name, exact=True)
    touch(box)
    shell("input keycombination KEYCODE_CTRL_LEFT KEYCODE_A; input keyevent KEYCODE_DEL")
    shell("input text '" + text.replace(" ", "%s").replace("'", "'\\''") + "'")
    time.sleep(0.3)


def sideways(words):
    """Scrolls the buttons for the selected records until one is fully in view."""
    for _ in range(4):
        row = see("selected")
        found, width = look(words, exact=True), max(n.right for n in screen())
        if found and found.right < width - 60:
            return
        middle = (row.top + row.bottom) // 2
        shell(f"input swipe {width - 100} {middle} {width - 500} {middle} 300")
        time.sleep(0.5)
    raise SystemExit(f"FAILED: can't scroll to {words!r}")


def close_keyboard():
    if "mInputShown=true" in shell("dumpsys input_method"):
        shell("input keyevent KEYCODE_BACK")  # closes only the keyboard while there is one
        time.sleep(0.6)


def back():
    shell("input keyevent KEYCODE_BACK")
    time.sleep(0.5)


def picture(name):
    PICTURES.mkdir(exist_ok=True)
    (PICTURES / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p"))


def step(name, shot=None):
    """Everything that can be tapped needs a name for screen readers and room for a finger."""
    density = int(re.findall(r"\d+", shell("wm density"))[-1]) / 160
    nodes = screen()
    height = max(n.bottom for n in nodes)
    for at, node in enumerate(nodes):
        # Skips what is only partly in view, at the edge of something that scrolls.
        if not node.clickable or node.bottom - node.top < 4 or node.top <= 0 or node.bottom >= height - 200 or (node.right - node.left) / density < 32:
            continue
        inside = [node]
        for other in nodes[at + 1:]:
            if other.depth <= node.depth:
                break
            inside.append(other)
        words = next((n.text or n.name for n in inside if n.text or n.name), "")
        size = round((node.bottom - node.top) / density)
        if not words:
            problems.append(f"{name}: something without a name at {node.left},{node.top}")
        elif size < 24:  # what the accessibility guidelines (WCAG 2.2) ask for; Android reaches 48 by itself where nothing is next to it
            problems.append(f"{name}: {words!r} is only {size} high")
    if shot:
        picture(shot)
    print(f"  ok  {name} ({time.time() - began:.0f} s)", flush=True)


def menu(item):
    tap("Open menu", exact=True)
    tap(item, exact=True)


def start(clean=True):
    if clean:
        shell(f"pm clear {APP}")
    shell(f"am force-stop {APP}; am start -W -n {APP}/tools.opsdesk.ns.MainActivity")
    # Until its window is in front, Android throws taps away.
    end = time.time() + 30
    while not re.search(rf"mCurrentFocus=.*{re.escape(APP)}/", shell("dumpsys window displays", check=False)) and time.time() < end:
        time.sleep(0.3)


def sample():
    start()
    tap("Just looking? Try with sample data")
    see("Active, 6 records")


# ---- Parts -----------------------------------------------------------------------------


def records():
    start()
    see("Connect to Cloudflare")
    step("sign-in page", "01-connect")
    type_into("Cloudflare key", "not a key")
    close_keyboard()
    tap("Connect", exact=True)
    see("doesn't look like a Cloudflare key")
    step("a wrong key is explained")
    sample()
    step("records", "02-records")
    tap("Open menu", exact=True)
    see("Overview", exact=True)
    step("menu", "03-menu")
    type_into("Search all domains and records", "mail.example.com")
    see("MX  example.com")
    step("search across domains")
    close_keyboard()
    tap("MX  example.com")
    see("Edit MX example.com")
    type_into("Filter records", "zzz")
    see("Nothing matches your filter.")
    type_into("Filter records", "ftp")
    close_keyboard()
    see("Edit A ftp.example.com")
    gone("Edit MX example.com")
    step("filter")

    tap("Edit A ftp.example.com", exact=True)
    see("Edit record", exact=True)
    step("edit a record", "04-edit")
    type_into("IPv4 address", "999.1.1.1")
    time.sleep(1.5)
    picture("04-keyboard")
    close_keyboard()
    tap("Save", exact=True)
    see("is not an IPv4 address")
    step("a wrong value is explained")
    type_into("IPv4 address", "192.0.2.77")
    close_keyboard()
    tap("Save", exact=True)
    see("Record saved.")
    see("192.0.2.77")
    step("saved, with undo", "05-saved")
    tap("Undo", exact=True)
    see("Undone.")
    see("192.0.2.10")
    step("undo an edit")
    tap("Delete A ftp.example.com", exact=True)
    see("Delete this record?")
    step("asks before deleting", "06-delete")
    tap("Delete", exact=True)
    see("Deleted A ftp.example.com.")
    see("Nothing matches your filter.")
    tap("Undo", exact=True)
    see("Edit A ftp.example.com")
    step("delete and undo")

    tap("Add record", exact=True)
    tap("Type", exact=True)
    step("choose a type", "07-type")
    tap("MX", exact=True)
    see("Priority (lowest is tried first)")
    type_into("Name", "post")
    see("post.example.com")
    type_into("Mail server", "mx.example.net")
    close_keyboard()
    tap("Save", exact=True)
    see("Record added.")
    type_into("Filter records", "post")
    close_keyboard()
    see("10 mx.example.net")
    step("add a record")

    tap("Export records", exact=True)
    tap("SAVE" if look("SAVE", exact=True) else "Save", exact=True)
    see("Records saved.")
    saved = shell("cat /sdcard/Download/example.com*.txt /sdcard/Documents/example.com*.txt 2>/dev/null", check=False)
    assert "mx.example.net" in saved, saved
    shell("rm -f /sdcard/Download/example.com*.txt /sdcard/Documents/example.com*.txt", check=False)
    step("export to a file")
    tap("Version ")
    time.sleep(2)
    start_again = f"am start -W -n {APP}/tools.opsdesk.ns.MainActivity"
    shell(start_again)
    see("Records saved.")
    step("a link leaves the app as it was")


def health():
    sample()
    tap("Health", exact=False)
    see("Your server's real address is visible")
    step("health", "10-health")
    touch(scroll_to("Review fix: No DMARC record"))
    see("Add record", exact=True)
    see("_dmarc.example.com")
    tap("Save", exact=True)
    see("Record added.")
    step("a fix is reviewed and added")
    touch(scroll_to("Turn on: DNSSEC"))
    tap("Turn on", exact=True)
    see("DNSSEC is on.")
    step("DNSSEC")

    shell("input swipe 500 600 500 2000 200; input swipe 500 600 500 2000 200")
    tap("Features", exact=True)
    touch(scroll_to("Zone settings", exact=True))
    switch = scroll_to("Always use https")
    step("features", "11-features")
    touch(switch)
    see("Always use https is on.")
    step("a setting is changed")

    menu("example.org")
    see("2 records changed outside this app")
    step("changes made outside the app", "12-outside")
    tap("See changes", exact=True)
    see("192.168.1.4")
    step("what was changed", "13-outside-details")
    tap("Open Restore", exact=True)
    see("3 records, latest")
    step("copies to go back to", "14-restore")
    tap("Compare")
    see("Go back to how example.org was")
    tap("Make 2 changes", exact=True)
    see("Restored to")
    see("Active, 2 records")
    step("go back to a copy")
    tap("Undo", exact=True)
    see("Active, 3 records")
    tap("See changes", exact=True)
    tap("These are fine", exact=True)
    gone("changed outside this app since")
    step("undo going back, and confirm the changes")

    menu("History and undo")
    see("Went back to an earlier copy on example.org")
    step("history", "15-history")
    tap("Details")
    see("Added  AAAA @")
    step("details of a change")
    tap("Close", exact=True)
    touch(scroll_to("Undo: Changed setting always use https"))
    see("Undone.")
    step("undo a setting from the history")


def pages():
    sample()
    menu("Overview")
    see("4 domains in 1 account")
    step("overview", "16-overview")
    tap("example.net: ")
    see("Not active yet, 1 record")
    step("the overview leads to a domain")

    menu("All features")
    see("For a domain", seconds=40)
    step("all features", "17-all-features")
    type_into("Search features", "list dns records")
    close_keyboard()
    tap("View, DNS Records")
    see("Needs one of these permissions")
    step("one feature", "18-feature")
    touch(scroll_to("View", exact=True))
    scroll_to("6 found.") if look("example.com") else scroll_to("found.")
    step("its result")
    back()
    see("Search features")
    menu("Accounts")
    see("Leave sample data")
    touch(scroll_to("Open: Licences"))
    see("includes the following software", seconds=20)
    step("licences")
    back()
    touch(scroll_to("Leave", exact=True))
    see("Connect to Cloudflare")
    step("leave the sample data")


def several():
    sample()
    tap("Select", exact=True)
    see("0 selected")
    tap("Select all", exact=True)
    see("6 selected")
    step("select several", "20-select")
    sideways("TTL")
    tap("TTL", exact=True)
    tap("1 hour", exact=True)
    see("Set TTL to 1 hr on example.com?")
    step("review before changing several", "21-review")
    tap("Make 6 changes", exact=True)
    see("6 changes made on example.com.")
    see("TTL 1 hr")
    step("change several")
    tap("Undo", exact=True)
    see("Undone.")
    see("auto TTL")
    step("undo them together")

    tap("Set up email", exact=True)
    see("Email service")
    step("email setup", "22-email")
    tap("Review changes", exact=True)
    see("Set up Google Workspace on example.com?")
    see("smtp.google.com")
    step("review the email setup", "23-email-review")
    tap("Cancel", exact=True)
    tap("Set up email", exact=True)
    tap("Email service", exact=True)
    tap("Microsoft 365", exact=True)
    see("MX address")
    tap("Review changes", exact=True)
    see("Paste the MX address")
    step("what is missing is explained")
    tap("Cancel", exact=True)

    node = see("www", exact=True)
    shell(f"input swipe {node.left + 5} {node.top + 5} {node.left + 5} {node.top + 5} 900")
    see("1 selected")
    step("a long press selects")
    back()
    gone("1 selected")
    tap("Select", exact=True)
    tap("www", exact=True)
    see("1 selected")
    sideways("Copy to...")
    see("1 selected")
    tap("Copy to...", exact=True)
    see("Copy 1 record")
    tap("Copy to", exact=True)
    tap("example.org", exact=True)
    step("copy to another domain", "24-copy")
    tap("Review changes", exact=True)
    see("Copy 1 record from example.com on example.org?")
    tap("Make 1 change", exact=True)
    see("1 change made on example.org.")
    menu("example.org")
    see("Edit CNAME www.example.org")
    step("the copy is in the other domain")


def accounts():
    start()
    keys = ("sample-first-account-000001", "sample-second-account-00002")
    type_into("Cloudflare key", keys[0])
    close_keyboard()
    tap("Connect", exact=True)
    see("Active, 6 records")
    menu("Accounts")
    see("Open now")
    tap("Add account", exact=True)
    see("Add another account")
    type_into("Cloudflare key", keys[1])
    close_keyboard()
    tap("Connect", exact=True)
    see("Active, 6 records")
    menu("Accounts")
    see("Saved on this device")
    step("two accounts", "30-accounts")
    tap("Rename: Sample account (2)", exact=True)
    see("Name and colour")
    type_into("Name", "Work")
    close_keyboard()
    tap("Colour", exact=True)
    tap("Orange", exact=True)
    step("name and colour", "31-rename")
    tap("Save", exact=True)
    see("Rename: Work")
    menu("example.com")
    tap("Delete A ftp.example.com", exact=True)
    see("Work", exact=True)
    step("every question names the account", "32-question")
    tap("Delete", exact=True)
    see("Deleted A ftp.example.com.")
    start(clean=False)
    see("Active, 6 records")
    see("Work", exact=True)
    step("keys, names and the last account are still there after a restart")
    menu("History and undo")
    see("Deleted A ftp.example.com")
    step("so is the history")
    menu("Overview")
    see("Not checked yet") if look("From the last copy on this device") is None else None
    tap("Check all accounts now", exact=True)
    see("Checked ", seconds=30)
    step("overview of both accounts", "33-overview")
    touch(scroll_to("Switch to: Sample account"))
    see("Active, 6 records")
    see("Sample account", exact=True)
    step("switch accounts")

    # The emulator lets its owner look at the app's files. Nobody else can, and there is nothing to read.
    if "uid=0" in shell("su 0 id", check=False):
        folder = f"/data/data/{APP}/files"
        files = shell(f"su 0 find {folder} -type f", check=False).split()
        assert any(f.endswith("vault.dat") for f in files) and any(f.endswith("history.dat") for f in files) and any("/copies/" in f for f in files), files
        shell(f"su 0 sh -c 'echo planted > /data/data/{APP}/cache/probe'")  # proves that looking works
        assert "probe" in shell(f"su 0 grep -rlF planted /data/data/{APP}", check=False)
        for secret in (*keys, "ftp.example.com", "192.0.2.10", "Work"):
            found = shell(f"su 0 grep -rlF '{secret}' /data/data/{APP}", check=False)
            if found.strip():
                raise SystemExit(f"FAILED: {secret!r} can be read in {found}")
        step(f"{len(files)} saved files, and nothing readable in them")
    else:
        problems.append("couldn't look at the saved files")

    menu("Accounts")
    tap("Remove: Sample account", exact=True)
    see("Remove Sample account?")
    tap("Remove", exact=True)
    see("Connect to Cloudflare", seconds=20) if look("Active, 6 records") is None else None
    see("Active, 6 records")
    menu("Accounts")
    gone("Switch to: ")
    step("remove an account")


def looks():
    """Pictures in the other colours, sizes and text sizes, for a person to compare with the Windows app."""
    try:
        shell("cmd uimode night no")
        sample()
        step("light colours", "40-light")
        tap("Health")
        see("Your server's real address is visible")
        picture("41-light-health")
        menu("example.org")
        tap("See changes", exact=True)
        see("192.168.1.4")
        picture("42-light-question")
        tap("Decide later", exact=True)
        shell("cmd uimode night yes; settings put system font_scale 2.0")
        menu("example.com")
        see("Active, 6 records")
        step("text at 200%", "43-large-text")
        tap("Add record", exact=True)
        see("Points a name to")
        picture("44-large-text-question")
        back()
        shell("settings put system font_scale 1.0; wm size 1600x2560; wm density 240")
        see("Search all domains and records")
        step("tablet", "45-tablet")
        assert not look("Open menu"), "the menu should stay open on a tablet"
        shell("wm size 2560x1600")
        see("Search all domains and records")
        step("wide tablet, as on Windows", "46-tablet-wide")
        tap("Health")
        see("Your server's real address is visible")
        picture("47-tablet-health")
        shell("wm size reset; wm density reset")
        see("Open menu")
        tap("Records", exact=True)
        see("Proxied, auto TTL")
        step("back to the size of a phone")
    finally:
        shell("wm size reset; wm density reset; settings put system font_scale 1.0; cmd uimode night yes")


PARTS = {f.__name__: f for f in (records, health, pages, several, accounts, looks)}


def crashes():
    """What the phone wrote down about the app, or the whole phone, going wrong."""
    log = adb("logcat", "-d", check=False).decode(errors="replace").splitlines()
    PICTURES.mkdir(exist_ok=True)
    (PICTURES / "logcat.txt").write_text("\n".join(log), encoding="utf8")
    starts = [at for at, line in enumerate(log) if f"Process: {APP}" in line or f">>> {APP} <<<" in line or "OpsDeskNS" in line or f"ANR in {APP}" in line]
    return [line for at in starts[:3] for line in log[at:at + 25]]


def main():
    apk, *wanted = sys.argv[1:]
    adb("wait-for-device")
    if apk != "-":
        adb("install", "-r", apk)
    shell("settings put global window_animation_scale 0; settings put global transition_animation_scale 0; cmd uimode night yes")
    # A slow emulator says that its own System UI isn't responding, right over the app. Trouble with the app is still found in the log.
    shell("settings put global hide_error_dialogs 1")
    adb("logcat", "-c", check=False)
    for name in wanted or PARTS:
        print(name, flush=True)
        PARTS[name]()
    found = crashes()
    if found or problems:
        raise SystemExit("FAILED:\n" + "\n".join([*problems, *found]))
    print("Everything works.")


try:
    main()
except SystemExit as failure:
    if failure.code:
        print("\n".join(crashes()) or "The app didn't crash.", flush=True)
    raise
