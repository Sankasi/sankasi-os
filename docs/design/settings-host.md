# Sankasi Settings — Design Reference

**A host for contributed panes, and the contract that makes contribution cheap**

| | |
|---|---|
| Product | Sankasi OS 1.0 |
| Surface | Settings host, pane contract, sidebar ordering, pane search |
| Status | Design reference |
| Audience | Settings host, Cell, Permission Broker engineers; design review |
| Companion | `sankasi-desktop-design-guide.md`, `sankasi-security-architecture.md` |

---

## 1. Role

Sankasi Settings is a **platform surface**, not an application with a settings screen. Every
component that has something to configure contributes a pane to it; the host supplies the
frame and nothing else.

The design target, stated as a ratio: **roughly one in five installed bundles contributes a
settings pane.** The sidebar, the search index and the pane loader are all sized for that
ratio, not for a fixed list decided at design time.

Everything in this document follows from one commitment:

> **The pane is a contract, not a subclass.**

There is no shared base class, no shared view controller, no linked settings library. What
is shared is a vocabulary of declaration and appearance. Anything that satisfies the
contract participates — including a pane written in a different toolkit, and including a
pane that runs in its own process at a different privilege level.

---

## 2. What Settings is not

Three negative definitions, because each is a design trap that the contract must prevent.

**It is not a configuration store.** Settings does not own the values it edits. A pane
writes to whatever owns the value — a service's own store, a session's defaults, a
capability's policy. The host holds no value database, which is why a pane can be developed
and shipped without the host knowing what a setting means.

**It is not a launcher for private preferences.** A pane that opens a second window with its
own layout, or that presents settings belonging to no other component, is not a contribution
— it is an application that has not been written. The contract requires the pane to
present itself through the host's frame.

**It is not the place privileges are granted by default.** Panes that need a capability
declare it, and the capability is granted by the component that owns it. The settings host
brokers; it does not authorise.

---

## 3. The pane contract

A contributed pane declares six things. The set is small on purpose: every field is one the
host needs in order to *place* a pane, not one it needs in order to *render* it.

| Field | Kind | Why the host needs it |
|---|---|---|
| Current identity | identifier | addressing, from a URL and from the sidebar |
| Previous identity | identifier | so a rename does not orphan saved references |
| Roam policy | set of value classes | so the host knows which of the pane's values may follow the user |
| Search vocabulary | file of terms | so the pane is findable by words its title never uses |
| Symbol | named glyph | the pane's mark in the sidebar |
| Enclosure colour | colour | the tint behind the symbol, per pane |

### 3.1 Two identities

Carrying a previous identity alongside the current one is deliberate compatibility debt,
made explicit in the declaration rather than buried in the host's loader.

The rules:

- The host resolves a reference by current identity, then by previous identity.
- An external link may use either. The pane receives the same entry point either way.
- A pane may declare no previous identity, which means "this pane was never called anything
  else" — a legitimate and preferable state for a new pane.
- Previous identity is not a chain. There is one previous; a pane that has been renamed
  twice does not accumulate a history the host must walk.

**Why this is worth a field:** the alternative is that every rename silently breaks every
saved reference and every deep link, and the breakage is discovered by users rather than
by the component that renamed. One extra declaration field removes a whole failure class.

### 3.2 Roam policy is per pane

A pane declares which classes of its own values may follow a user between machines.

Three classes, and a pane must classify every value it writes:

| Class | Roams | Examples of the kind of value |
|---|---|---|
| Preference | yes | a mode the user chose, meaningful anywhere |
| Machine fact | no | a device name, a display arrangement, a local path |
| Secret | never — to separate storage | anything credential-shaped |

**Why the pane decides, not the host:** the pane knows what each of its values means. A
host that inferred roaming from type would roam a path because it is a string. A host that
asked the user per value would ask thousands of times.

**Secrets never roam through this mechanism at all.** A secret is not a roam policy of
"no"; it is a different storage class, owned by Vault. A pane that handles a secret asks
Vault for it and never puts it in a settings value.

### 3.3 Search vocabulary is a file, not a derivation

The pane supplies a list of terms. The host does not derive terms from the pane's title,
because the terms a user searches for are not the words the designer chose for the title.

A pane titled after its mechanism, whose users search for the outcome, must be able to say
so. That is the entire feature.

### 3.4 Symbol in enclosure

Every pane's mark is a symbol drawn inside a rounded enclosure tinted with the pane's
declared colour.

Two consequences:

- **Panes do not ship icons.** They ship a symbol name and a colour. A pane cannot drift
  from the platform's icon language because it does not own one.
- **Enclosure colour is per pane, not per group.** Two panes in the same sidebar section may
  carry different tints. Colour identifies the pane, not its category.

---

## 4. The host

The host presents four regions and owns no fifth.

```
+--------------------------------------------------------------+
| search                                                       |
+---------------------+----------------------------------------+
| sidebar             |  detail                                |
|  section            |   pane header (symbol, title, summary) |
|   pane row          |   pane body                            |
|   pane row          |                                        |
|  section            |                                        |
|   pane row          |                                        |
|  catch-all          |                                        |
+---------------------+----------------------------------------+
```

| Region | Owner | Contents |
|---|---|---|
| Search field | host | queries the pane index (§6) |
| Sidebar | host | declared ordering (§5) |
| Pane header | host, fed by pane | symbol, title, one-line summary |
| Pane body | pane | everything else |

**The header belongs to the host.** A pane supplies its title and summary and does not draw
them. This is what makes every pane legible in the same way at the same size, however it was
built.

**The host has no other chrome.** No toolbar, no footer, no per-pane buttons in a host-owned
strip. A pane that needs buttons puts them in its body.

### 4.1 Host budget

The host's code budget is small — **under five megabytes**, two orders of magnitude below the
applications that present documents. It contains a list, a search field, a header, and a
loader. A host that grows beyond that has begun to implement panes.

### 4.2 Capability profile

The host's declared capability is that of a **broker**:

- enumerate bundles that declare a pane,
- load a pane and give it a surface,
- read pane declarations,
- ask for a pane's index to be rebuilt.

It does not have namespace-wide read, it does not script other applications, and it does not
hold the capability to change security policy. **Runtime hardening is on**, and it can be on
precisely because the host does not do the work — the panes do.

This is the general rule stated as a budget: *an application's hardening posture follows its
job.* A broker can be hardened; an application that must drive other applications cannot.

---

## 5. The sidebar

The sidebar is a declared ordering file, not code.

| Property | Value |
|---|---|
| Ordered sections | 9 |
| Panes referenced | ~39 |
| Catch-all section | 1 |
| Alphabetically sorted sub-sections | 1, containing 8 items |

### 5.1 Three rules

**Ordering is data.** Adding a pane means declaring it in the ordering. The host does not
compile a list, and shipping a pane does not require shipping a host change.

**There is a catch-all.** A pane that appears in no declared section is still reachable. It
is neither dropped nor treated as an error. A newly contributed pane works before anyone
curates it, which is what makes contribution cheap.

**Sorting is per section.** Exactly one section is alphabetically sorted, and it is a set of
similar toggles with no natural sequence. Everywhere else the order is curated.

The rule behind the rule: **a global sort destroys grouping that carries meaning; a global
curated order demands curation for sets where alphabetical is obviously right.** Decide per
section, and default to curated.

### 5.2 What a section is not

A section is not a capability boundary. Panes in the same section have no shared privilege,
no shared lifecycle and no shared storage. The section is a reading order.

### 5.3 Rows

A row carries the pane's symbol, enclosure colour, title, and — where the pane declares one —
a short state summary (an enabled/disabled word, a chosen mode). The summary is text the
pane supplies, not a rendering of its body.

A row never carries controls. A toggle in the sidebar is a control that the detail area also
has, which means two sources of truth for one value and two places to handle a write
failure.

---

## 6. Search

Search is the only part of Settings that is not a list, and it is the only part that runs
out of process.

### 6.1 Structure

| Component | Runs | Does |
|---|---|---|
| Search field | host | accepts a query, shows results |
| Pane index | separate process | maps terms to panes and to sections within panes |
| Vocabulary sources | each pane | terms the pane answers to |

### 6.2 Why the index is out of process

Panes come and go independently of the settings window's lifetime. An index held in the
host would be rebuilt on every launch, and rebuilding is proportional to the number of
panes installed — one in five bundles.

An index in its own process outlives the window, is built once per change rather than once
per open, and can be invalidated precisely.

### 6.3 Two invalidation signals

The index is invalidated by exactly two events, and only these:

| Signal | Meaning |
|---|---|
| The set of panes changed | a bundle was installed, removed, or updated |
| A rebuild was requested | a pane's version or vocabulary changed, or a repair was requested |

**No polling, no per-query rebuild, no file watching.** Two named signals keep the index's
freshness auditable: if a pane cannot be found, the question is which signal failed to
arrive, not what the index happened to scan.

### 6.4 Result semantics

- A result names the pane and the section within it, and opens directly at that section.
- A result from a pane that has since been removed is shown as unavailable and does not open
  a blank detail area.
- Ranking is per pane, not per term, so a pane cannot win the first ten results by
  enumerating synonyms.

---

## 7. Addressing

Every pane is reachable by URL through its current or previous identity.

**Why this is a first-class requirement rather than a convenience:** a component that knows
the user has a problem can take them to the exact control. A sentence telling the user to
find a setting is a support cost paid forever; a link is paid once.

Rules:

- The URL form names a pane, and may name a section within it.
- A URL that names only a previous identity resolves to the current one.
- A URL to a pane that is not installed fails with a named error, not a blank window. The
  calling component must be able to tell the user which component is missing.
- The host does not accept a URL that names arbitrary content. The scheme addresses panes,
  nothing else.

---

## 8. Detail area

The pane presents itself in the detail area with three obligations:

**A header it does not draw.** Title and one-line summary are declared; the host renders
them.

**Content that reflows.** The detail area is resizable and the sidebar collapsible. A pane
that positions its content absolutely breaks on the first resize, and there is no host-side
layout to save it.

**A declared search anchor per section.** A pane with several sections must give each one a
term set, so that search can land inside it rather than at its top.

### 8.1 Section structure inside a pane

Panes are not required to have sections, but panes with more than roughly one screen of
content should. Three rules for panes that have them:

1. **Sections are visible together** where they fit; the detail area scrolls, it does not
   page. A pane that hides half its settings behind a tab makes the user remember where
   things are.
2. **A section that can be deep-linked is addressable** (§7).
3. **No apply button.** A value is written when it is changed. A settings surface with a
   pending-changes state makes the user's mistake invisible until they leave.

---

## 9. Privilege and consent

A pane declares its capability, and it receives it independently of the host.

| Concern | Owner |
|---|---|
| Declaring what a pane needs | the pane |
| Granting that capability | the component that owns the resource |
| Showing the user a consent prompt | Permission Broker |
| Storing the user's decision | Permission Broker |
| Brokering the pane's load | the host |

**The host never holds a pane's capability and never acts on its behalf.** A pane that needs
to read a calendar reads it, having been granted that; the host has no calendar access and
could not grant it if asked.

**Sandbox inheritance is a direction, not a stack.** A pane is confined by its own profile
(Cell), not by the host's plus its own. The host's profile constrains the host; a pane does
not become more capable because it loaded inside a broker, and does not become less capable
than its own declaration because the host is hardened.

### 9.1 The consent flows that live here

Two user decisions belong to a settings surface specifically, because they are reviews of
security state rather than configuration:

**Reviewing a capability list.** A user should be able to see what a component was granted,
not only what it is currently using. This is a pane, not a dialog.

**Reversing an override.** Where another surface minted a per-item approval (the file
browser does, for launch consent), the settings surface is where the accumulated overrides
are visible as a list. An approval that can only be made and never enumerated is not
consent.

---

## 10. Failure states

| Failure | Behaviour |
|---|---|
| A pane's bundle is missing | the row is absent from the sidebar; a deep link fails with a named error |
| A pane crashes on load | the detail area shows the failure for that pane; the sidebar and other panes survive |
| A pane is slow to load | the header renders from the declaration immediately; the body shows a loading state scoped to the body |
| A pane's declaration is invalid | the pane is refused with the specific field named; it is not silently dropped |
| A pane declares capability beyond what can be granted | the pane loads without that capability and its dependent controls are disabled with a reason |
| The index process is unavailable | search is unavailable and says so; browsing panes is unaffected |
| A pane writes a value and the owner refuses | the control reverts and shows why; the pane does not hold a pending state |

The pattern, the same as the file browser's: **failure is scoped to the pane, never to the
host.**

---

## 11. What a pane must not do

A short list, because each item is a request the host will receive and must refuse.

| Refusal | Reason |
|---|---|
| Open its own window | the pane is presented in the detail area |
| Ship its own icon file | it declares a symbol and an enclosure colour |
| Draw its own header | the host renders it, so all panes read alike |
| Hold a list of panes | ordering is the host's data, not a pane's |
| Store another component's values | it edits the owner; it does not become the owner |
| Add an apply button | writes are immediate |
| Set its own search terms at runtime | vocabulary is declared, so the index is deterministic after a change signal |
| Require the host to know what the setting means | the host renders a contract; it does not interpret a pane |

---

## 12. Specification summary

### 12.1 Contract

| Field | Value |
|---|---|
| Declared fields per pane | 6 |
| Identities carried | 2 (current, previous) |
| Roam classes | 3 (preference, machine fact, secret) |
| Icon declaration | symbol name + enclosure colour |
| Search vocabulary | declared file, per pane and per section |

### 12.2 Host

| Item | Value |
|---|---|
| Regions | 4 (search, sidebar, header, body) |
| Code budget | under 5 MB |
| Capability | broker only |
| Runtime hardening | on |
| Own configuration storage | none — values live with their owners |

### 12.3 Sidebar

| Item | Value |
|---|---|
| Ordered sections | 9 |
| Panes referenced | ~39 |
| Catch-all | present |
| Alphabetically sorted sections | 1 (8 items) |

### 12.4 Search

| Item | Value |
|---|---|
| Index location | separate process |
| Invalidation signals | 2 (pane set changed, rebuild requested) |
| Result granularity | pane + section |
| Index source | pane-declared vocabulary only |

### 12.5 Scale target

| Item | Value |
|---|---:|
| Installed bundles contributing a pane | ~1 in 5 |
| Panes the sidebar must present without curation | all, via catch-all |
| Panes rebuilt per index rebuild | all — the reason the index outlives the window |

---

## 13. Open items

1. **Capability-over-declaration policy.** §10 says a pane loads without a capability it
   cannot be granted. Whether the host should refuse the pane entirely instead is undecided
   and depends on how common over-declaration turns out to be.
2. **Pane-to-pane links.** Panes can be deep-linked from outside (§7). Whether one pane may
   link to another is unspecified; the argument against is that it creates an undeclared
   dependency graph between components.
3. **Ordering precedence.** The ordering file is a host resource. Whether a component may
   contribute its own section membership at install time, rather than by editing the host's
   file, is unspecified. The current design favours the host file as the single source of
   truth and accepts that curation is a host-side act.
4. **Section state summaries.** §5.3 permits a row summary. Whether a summary may change
   without the pane being opened — and therefore whether the sidebar needs a live channel to
   panes — is undecided.
5. **Index format.** Only the index's existence, inputs and invalidation are specified here.
   Its storage and query language belong to the search component.

---

Copyright 2026 the Sankasi OS authors
