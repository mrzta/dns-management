"""Uses the installed snap the way a person does, through what screen readers see, with pretend accounts. It never touches Cloudflare.

    bash ubuntu/desktop.sh python3 ubuntu/test-ui.py [part ...]

Parts: records health pages several accounts keyring looks wayland. All of them when none is given. Pictures go to ubuntu/pictures.
"""
import os
import re
import subprocess
import sys
import tempfile
import time
import warnings
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

warnings.filterwarnings("ignore")
APP = "opsdesk-ns"
PICTURES = Path(__file__).parent / "pictures"
DATA = Path.home() / "snap" / APP / "common" / "pretend"
began = time.time()
problems = []
expected = []
running = None


def run(*command, check=True, **more):
    return subprocess.run(command, check=check, capture_output=True, text=True, timeout=60, **more).stdout


# ---- What is on the screen ----------------------------------------------------------------


class Node:
    """One thing on the screen, as a screen reader gets it."""

    def __init__(self, it, inside):
        self.it, self.inside = it, inside
        self.role, self.name = it.get_role_name(), it.get_name() or ""
        states = it.get_state_set()
        self.shown = states.contains(Atspi.StateType.VISIBLE)
        self.enabled = states.contains(Atspi.StateType.SENSITIVE)
        self.checked = states.contains(Atspi.StateType.CHECKED) or states.contains(Atspi.StateType.PRESSED)

    @property
    def text(self):
        try:
            if self.it.get_text_iface():
                return Atspi.Text.get_text(self.it, 0, -1) or ""
        except GLib.Error:
            pass
        return ""

    def says(self, words, exact):
        return words == self.name or (not exact and words in self.name)


def screen():
    """Everything in the app, from top to bottom. Only the dialog when one is open."""
    desktop = Atspi.get_desktop(0)
    app = next((a for a in (desktop.get_child_at_index(i) for i in range(desktop.get_child_count())) if a and a.get_name() == APP), None)
    nodes, dialogs = [], []

    def walk(it, inside):
        try:
            node = Node(it, inside)
            if not node.shown and node.role not in ("application", "frame"):
                return
            nodes.append(node)
            if node.role == "list" and it.get_child_count() > 60:
                for i in range(60):  # Cloudflare's list of features is very long
                    walk(it.get_child_at_index(i), node)
                return
            if node.role == "dialog" or (node.role == "alert" and node.name):  # the messages with Undo are alerts without a name
                dialogs.append(len(nodes) - 1)
            for i in range(it.get_child_count()):
                child = it.get_child_at_index(i)
                if child:
                    walk(child, node)
        except GLib.Error:
            pass  # it went away meanwhile

    if app:
        app.clear_cache()
        walk(app, None)
    if not dialogs:
        return nodes
    top = nodes[dialogs[-1]]

    def is_in(node):
        while node:
            if node is top:
                return True
            node = node.inside
        return False

    return [n for n in nodes if is_in(n)]


def look(words, exact=False, nodes=None):
    nodes = nodes if nodes is not None else screen()
    return next((n for n in nodes if n.says(words, True)), None) or (None if exact else next((n for n in nodes if n.says(words, False)), None))


def fail(why):
    picture("failed")
    names = dict.fromkeys(f"{n.role}: {n.name}" for n in screen() if n.name and n.role != "label" or n.role == "label" and n.name)
    raise SystemExit(f"FAILED: {why} There is: " + " | ".join(names))


def see(words, seconds=15, exact=False):
    end = time.time() + seconds
    while True:
        if found := look(words, exact):
            return found
        if time.time() > end:
            fail(f"{words!r} is not on the screen.")
        time.sleep(0.2)


def gone(words, seconds=10):
    end = time.time() + seconds
    while look(words):
        if time.time() > end:
            fail(f"{words!r} is still on the screen.")
        time.sleep(0.2)


# ---- Doing things ----------------------------------------------------------------------------


def can_click(node):
    try:
        actions = [Atspi.Action.get_action_name(node.it, i) for i in range(Atspi.Action.get_n_actions(node.it))] if node.it.get_action_iface() else []
        return actions.index("click") if "click" in actions else None
    except GLib.Error:
        return None


def click(words, seconds=15):
    """Presses a button, or clicks a line in a list with the mouse."""
    end = time.time() + seconds
    while True:
        nodes = [n for n in screen() if n.says(words, True)]
        for node in nodes:
            at = can_click(node)
            if at is not None and node.enabled:
                Atspi.Action.do_action(node.it, at)
                time.sleep(0.4)
                return
        line = next((n for n in nodes if n.role in ("label", "list item", "check box")), None)
        if line:
            mouse(line)
            return
        if time.time() > end:
            fail(f"{words!r} can't be clicked.")
        time.sleep(0.2)


def window():
    ids = run("xdotool", "search", "--onlyvisible", "--name", "^OpsDesk NS$", check=False).split()
    return ids[-1] if ids else None


def mouse(node):
    """The place is given from the corner of the window, so add where that is."""
    try:
        Atspi.Component.scroll_to(node.it, Atspi.ScrollType.ANYWHERE)
    except GLib.Error:
        pass
    time.sleep(0.2)
    box = Atspi.Component.get_extents(node.it, Atspi.CoordType.WINDOW)
    if os.environ.get("SHOW_CLICKS"):
        print(f"      {node.role} {node.name!r} at {box.x},{box.y} {box.width}x{box.height} in", run("xdotool", "getwindowgeometry", window()).split(), flush=True)
    place = dict(re.findall(r"(\w+)=(-?\d+)", run("xdotool", "getwindowgeometry", "--shell", window())))
    # GTK leaves out some borders here, which adds up to a little less than half a line.
    x, y = int(place["X"]) + box.x + box.width // 2 + 10, int(place["Y"]) + box.y + box.height // 2 + 12
    run("xdotool", "mousemove", str(x), str(y), "click", "1")
    time.sleep(0.4)


def keys(*names):
    run("xdotool", "key", "--clearmodifiers", "--delay", "60", *names)
    time.sleep(0.3)


def fill(words, text):
    """Replaces what is in a box."""
    node = see(words)
    boxes = [n for n in screen() if words in n.name and n.it.get_editable_text_iface()]
    if not boxes:
        fail(f"{words!r} isn't a box to type in ({node.role}).")
    box = next((b for b in boxes if b.role in ("text", "password text", "entry")), boxes[-1])
    Atspi.EditableText.set_text_contents(box.it, text)
    time.sleep(0.4)


def choose(words, downs):
    """Opens a list to choose from, and goes down so many times."""
    node = next((n for n in screen() if words in n.name and n.role in ("list item", "combo box", "toggle button")), None) or see(words)
    mouse(node)
    time.sleep(0.4)
    keys(*["Home"], *["Down"] * downs, "Return")


def picture(name):
    PICTURES.mkdir(exist_ok=True)
    run("import", "-window", "root", str(PICTURES / f"{name}.png"), check=False)


def step(name, shot=None):
    for node in screen():
        if can_click(node) is not None and not node.name and not (node.inside and node.inside.name):
            problems.append(f"{name}: a {node.role} without a name")
    if shot:
        time.sleep(0.4)
        picture(shot)
    print(f"  ok  {name} ({time.time() - began:.0f} s)", flush=True)


def stop():
    global running
    if running:
        subprocess.run(["pkill", "-f", "^/snap/opsdesk-ns/.*/bin/opsdesk-ns"], check=False)
        running.wait(20)
        running = None
        time.sleep(1)


def start(clean=True, **environment):
    global running
    stop()
    if clean:
        subprocess.run(["rm", "-rf", str(DATA)], check=True)
    log = open("app.log", "a")
    running = subprocess.Popen(["snap", "run", APP, "--pretend"], stdout=log, stderr=log, env={**os.environ, **environment})
    end = time.time() + 60
    while not screen():
        if running.poll() is not None or time.time() > end:
            raise SystemExit("FAILED: the app didn't open.\n" + open("app.log").read()[-3000:])
        time.sleep(0.5)


def sample(**environment):
    start(**environment)
    click("Just looking? Try with sample data")
    see("Active, 6 records")


def menu(item):
    click(item)


# ---- Parts -------------------------------------------------------------------------------------


def records():
    start()
    see("Connect to Cloudflare")
    step("sign-in page", "01-connect")
    run("xdotool", "windowminimize", window())
    time.sleep(1)
    assert not window(), "the window should be minimized"
    try:
        subprocess.run(["snap", "run", APP, "--pretend"], check=True, timeout=20)
    except subprocess.TimeoutExpired:
        fail("Opening the app again opens a second one.")
    end = time.time() + 10
    while not window():
        if time.time() > end:
            fail("Opening the app again doesn't bring its window back.")
        time.sleep(0.3)
    desktop = Atspi.get_desktop(0)
    names = [desktop.get_child_at_index(i).get_name() for i in range(desktop.get_child_count())]
    assert names.count(APP) == 1, names
    step("opening it again shows the same window")
    fill("Cloudflare key", "not a key")
    click("Connect")
    see("doesn't look like a Cloudflare key")
    step("a wrong key is explained")
    sample()
    step("records", "02-records")
    fill("Search all domains and records", "mail.example.com")
    see("MX example.com", exact=True)
    step("search across domains")
    click("MX example.com")
    see("Edit MX example.com", exact=True)
    fill("Filter records", "zzz")
    see("Nothing matches your filter.")
    fill("Filter records", "ftp")
    see("Edit A ftp.example.com", exact=True)
    gone("Edit MX example.com")
    step("filter")

    click("Edit A ftp.example.com")
    see("Edit record")
    step("edit a record", "04-edit")
    fill("IPv4 address", "999.1.1.1")
    click("Save")
    see("is not an IPv4 address")
    step("a wrong value is explained", "05-wrong")
    fill("IPv4 address", "192.0.2.77")
    click("Save")
    see("Record saved.")
    see("192.0.2.77")
    step("saved, with undo", "06-saved")
    click("Undo")
    see("192.0.2.10")
    see("Undone.")
    step("undo an edit")
    click("Delete A ftp.example.com")
    see("Delete this record?")
    step("asks before deleting", "07-delete")
    click("Delete")
    see("Deleted A ftp.example.com.")
    see("Nothing matches your filter.")
    click("Undo")
    see("Edit A ftp.example.com")
    step("delete and undo")

    click("Add record")
    see("Points a name to a server")
    choose("Type", 3)
    see("Says which server receives email.")
    fill("Name (@", "post")
    see("For post.example.com")
    fill("Mail server", "mx.example.net")
    step("add an MX record", "08-add")
    click("Add")
    see("Record added.")
    fill("Filter records", "post")
    see("10 mx.example.net")
    step("add a record")


def health():
    sample()
    click("Health (2)")
    see("Your server's real address is visible")
    step("health", "10-health")
    click("Review fix: No DMARC record")
    see("For _dmarc.example.com")
    click("Add")
    see("Record added.")
    step("a fix is reviewed and added")
    click("Turn on: DNSSEC")
    see("Turn on DNSSEC for example.com?")
    click("Turn on")
    see("DNSSEC is on.")
    step("DNSSEC")

    click("Features")
    click("Zone settings")
    see("Always use https")
    step("features", "11-features")
    mouse(see("Always use https", exact=True))
    see("Always use https is on.")
    step("a setting is changed")

    menu("example.org")
    see("2 records changed outside this app")
    step("changes made outside the app", "12-outside")
    click("See changes")
    see("192.168.1.4")
    step("what was changed", "13-outside-details")
    click("Open Restore")
    see("3 records, latest")
    step("copies to go back to", "14-restore")
    compare = see("Compare: ").name
    click(compare)
    see("Go back to how example.org was")
    click("Make 2 changes")
    see("Restored to")
    see("Active, 2 records")
    step("go back to a copy")
    click("Undo")
    see("Active, 3 records")
    click("See changes")
    click("These are fine")
    gone("changed outside this app since")
    step("undo going back, and confirm the changes")

    menu("History and undo")
    see("Went back to an earlier copy on example.org")
    step("history", "15-history")
    click(see("Details: Undid: Went back").name)
    see("Added  AAAA @")
    step("details of a change")
    click("Close")
    click(see("Undo: Changed setting always use https").name)
    see("Undone.")
    step("undo a setting from the history")


def pages():
    sample()
    menu("Overview")
    see("4 domains in 1 account")
    see("Recent changes")
    step("overview", "16-overview")
    click("1 health warning")
    see("Not active yet, 1 record")
    step("the overview leads to a domain")
    menu("All features")
    see("For a domain, ", seconds=30)
    step("all features", "17-all-features")
    fill("Search features", "list dns records")
    click("List DNS Records")
    see("Needs one of these permissions")
    step("one feature", "18-feature")
    click("View")
    see(" found.")
    step("its result", "19-result")
    menu("Accounts")
    see("Leave sample data")
    click("Licences")
    see("Licences")
    step("licences")
    keys("Escape")
    click("Leave")
    see("Connect to Cloudflare")
    step("leave the sample data")


def several():
    sample()
    click("Select")
    see("0 selected")
    click("Select all")
    see("6 selected")
    step("select several", "20-select")
    click("TTL")
    click("1 hour")
    see("Set TTL to 1 hr on example.com?")
    step("review before changing several", "21-review")
    click("Make 6 changes")
    see("6 changes made on example.com.")
    see("1 hr")
    step("change several")
    click("Undo")
    see("Undone.")
    see("Auto")
    step("undo them together")

    click("Set up email")
    see("Email service")
    step("email setup", "22-email")
    click("Review changes")
    see("Set up Google Workspace on example.com?")
    see("smtp.google.com")
    step("review the email setup", "23-email-review")
    click("Cancel")
    click("Set up email")
    choose("Email service", 1)
    see("MX address")
    click("Review changes")
    see("Paste the MX address")
    step("what is missing is explained")
    click("Cancel")

    click("Select")
    click("Select CNAME www.example.com")
    see("1 selected")
    click("Copy to...")
    see("Copy 1 record")
    choose("Copy to", 1)
    step("copy to another domain", "24-copy")
    click("Review changes")
    see("Copy 1 record from example.com on example.org?")
    click("Make 1 change")
    see("1 change made on example.org.")
    menu("example.org")
    see("Edit CNAME www.example.org")
    step("the copy is in the other domain")


def accounts():
    secret = ("sample-first-account-000001", "sample-second-account-00002")
    start()
    if look("keyring didn't open"):
        raise SystemExit("FAILED: the snap can't get its secret from the keyring.")
    fill("Cloudflare key", secret[0])
    click("Connect")
    see("Active, 6 records")
    menu("Accounts")
    see("Open now")
    click("Add account")
    see("Add another account")
    fill("Cloudflare key", secret[1])
    click("Connect")
    see("Active, 6 records")
    menu("Accounts")
    see("Saved on this PC")
    step("two accounts", "30-accounts")
    click("Rename: Sample account (2)")
    see("Name and colour")
    fill("Name", "Work")
    choose("Colour", 3)
    step("name and colour", "31-rename")
    click("Save")
    see("Rename: Work")
    menu("example.com")
    click("Delete A ftp.example.com")
    see("Work", exact=True)
    step("every question names the account", "32-question")
    click("Delete")
    see("Deleted A ftp.example.com.")
    start(clean=False)
    see("Active, 6 records")
    see("Account: Work")
    step("keys, names and the last account are still there after a restart")
    menu("History and undo")
    see("Deleted A ftp.example.com")
    step("so is the history")
    menu("Overview")
    see("From the last copy on this PC")
    click("Check all accounts now")
    see("Checked at ", seconds=30)
    step("overview of both accounts", "33-overview")
    click("Switch to: Sample account")
    see("Account: Sample account")
    step("switch accounts")

    files = [f for f in DATA.rglob("*") if f.is_file()]
    names = {f.name for f in files}
    assert {"vault.dat", "history.dat", "overview.dat"} <= names, names
    for file in files:
        for text in (*secret, "ftp.example.com", "192.0.2.10", "Work"):
            if text.encode() in file.read_bytes():
                raise SystemExit(f"FAILED: {text!r} can be read in {file}")
    assert DATA.stat().st_mode & 0o077 == 0, "others can look into the folder"
    step(f"{len(files)} saved files, and nothing readable in them")

    menu("Accounts")
    click("Remove: Sample account")
    see("Remove Sample account?")
    click("Remove")
    see("Account: Work", seconds=20)
    menu("Accounts")
    gone("Switch to: ")
    step("remove an account")


def keyring():
    """Without the keyring the key stays in memory only, and is saved as soon as the keyring works. Uses a keyring folder of its own."""
    expected.append("asking the keyring")
    folder = {**os.environ, "XDG_DATA_HOME": tempfile.mkdtemp()}

    def serve(*how, password=""):
        # It goes on in the background, so its output isn't waited for.
        subprocess.run(["gnome-keyring-daemon", "--replace", "--components=secrets", *how], input=password.encode(), env=folder, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30, check=True)
        time.sleep(1.5)

    def signal(name):
        run("pkill", name, "-x", "gnome-keyring-d")

    serve()  # as on a PC that logs in by itself: there is no keyring at all
    start()
    see("Ubuntu's keyring didn't open")
    step("a PC without a keyring", "80-no-keyring")
    fill("Cloudflare key", "sample-first-account-000001")
    click("Connect")
    see("Active, 6 records")
    menu("Accounts")
    see("Your key isn't saved")
    step("the key works, but isn't saved", "81-not-saved")
    click("Save it: Your key")
    see("Your key still isn't saved")
    step("what to do about it", "82-what-to-do")
    click("Close")
    assert not (DATA / "vault.dat").exists(), "a key was saved without the keyring"
    serve("--unlock", password="test")  # as after logging in with the password
    click("Save it: Your key")
    see("Active, 6 records")
    menu("Accounts")
    see("Open now")
    gone("Your key isn't saved")
    step("saved once the keyring works")
    start(clean=False)
    see("Active, 6 records")
    assert not (DATA / "unsaved").exists(), "history that can't be read again was left behind"
    step("the key is still there after a restart")

    signal("-STOP")  # as while Ubuntu asks for the password of the keyring
    try:
        start(clean=False)
        see("Opening your saved keys")
        see("Ubuntu may be asking for your password")
        step("waiting for the keyring", "83-waiting")
        click("Continue without saving")
        see("Ubuntu's keyring didn't open")
    finally:
        signal("-CONT")
    time.sleep(1)
    click("Try again")
    see("Active, 6 records")
    step("go on without it, and try again")


def looks():
    """Pictures in the other colours and sizes, for a person to look at."""
    sample(ADW_DEBUG_COLOR_SCHEME="prefer-dark")
    step("dark colours", "40-dark")
    click("Health (2)")
    see("Your server's real address is visible")
    step("dark health", "41-dark-health")
    menu("example.org")
    click("See changes")
    see("192.168.1.4")
    step("dark question", "42-dark-question")
    click("Decide later")
    run("xdotool", "windowsize", window(), "420", "760")
    time.sleep(1)
    step("narrow window", "43-narrow")
    click("Select")
    see("0 selected")
    step("select in a narrow window", "44-narrow-select")
    try:
        run("xrdb", "-merge", input="Xft.dpi: 192\n")
        sample()
        step("text at 200%", "45-large-text")
        click("Add record")
        see("Points a name to a server")
        step("large question", "46-large-question")
    finally:
        run("xrdb", "-merge", input="Xft.dpi: 96\n")


def wayland():
    """What Ubuntu's own desktop uses. Tests can't move the mouse there, so this only presses buttons."""
    weston = subprocess.Popen(["weston", "--backend=headless", "--socket=wayland-77", "--width=1280", "--height=860", "--idle-time=0"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        time.sleep(3)
        sample(WAYLAND_DISPLAY="wayland-77", GDK_BACKEND="wayland", XDG_SESSION_TYPE="wayland", DISPLAY="")
        step("opens on Wayland")
        click("Edit A ftp.example.com")
        fill("IPv4 address", "192.0.2.77")
        click("Save")
        see("Record saved.")
        see("192.0.2.77")
        click("Undo")
        see("Undone.")
        step("changes a record and undoes it")
        stop()
    finally:
        weston.terminate()


PARTS = {f.__name__: f for f in (records, health, pages, several, accounts, keyring, looks, wayland)}


def main():
    Atspi.init()
    Atspi.set_timeout(1500, 1500)
    for name in sys.argv[1:] or PARTS:
        print(name, flush=True)
        PARTS[name]()
    stop()
    log = open("app.log").read()
    # What GTK says about this small desktop, and a rounding difference in how it measures long texts.
    harmless = r"Flatpak portal version|Widget reports min height|gdk_frame_timings"
    harmless = "|".join([harmless, *expected])
    bad = [line for line in log.splitlines() if re.search(r"CRITICAL|panicked|-WARNING", line) and not re.search(harmless, line)]
    if problems or bad:
        raise SystemExit("FAILED:\n" + "\n".join(dict.fromkeys(problems + bad)))
    print("Everything works.")


try:
    main()
finally:
    if running:
        stop()
