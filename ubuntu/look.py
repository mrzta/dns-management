import sys, time, subprocess, gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
Atspi.init()
def walk(node, depth=0, out=None):
    out = [] if out is None else out
    try:
        name, role = node.get_name(), node.get_role_name()
        actions = [Atspi.Action.get_action_name(node, i) for i in range(Atspi.Action.get_n_actions(node))] if node.get_action_iface() else []
        out.append(f"{'  ' * depth}{role} {name!r} {actions or ''} {'text' if node.get_editable_text_iface() else ''}")
        for i in range(node.get_child_count()):
            child = node.get_child_at_index(i)
            if child: walk(child, depth + 1, out)
    except Exception as e:
        out.append(f"{'  ' * depth}? {e}")
    return out
for _ in range(20):
    desktop = Atspi.get_desktop(0)
    apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
    print([a.get_name() for a in apps if a])
    found = [a for a in apps if a and "opsdesk" in (a.get_name() or "").lower()]
    if found and len(walk(found[0])) > 5: break
    time.sleep(1)
def find(node, name):
    if node.get_name() == name and node.get_action_iface() and Atspi.Action.get_n_actions(node): return node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        hit = child and find(child, name)
        if hit: return hit
if len(sys.argv) > 2 and found:
    print("click:", Atspi.Action.do_action(find(found[0], sys.argv[2]), 0)); time.sleep(5)
print("\n".join(walk(found[0])) if found else "no app")
