# Notes for the user guide

Things users need to be told, collected as they come up during the build so the
guide and the in-app wording can be written from them. Not yet a guide.

## Kerf is applied once, by Box CAD

Box CAD's exported cut paths are already adjusted for the material's kerf: the
outside edge of every part is moved out by half the kerf, and holes are moved in
by the same amount, so the cut part measures what was drawn.

Most laser software has its own kerf setting. If it is also turned on, the
adjustment is applied twice and every part comes out too big. In LightBurn the
setting is **Kerf Offset** on each layer; it should be left at 0 for files from
Box CAD. A `.lbrn2` exported by Box CAD carries its own Cut layer with no kerf
offset. An imported SVG lands on whatever layer settings the user already has,
so that is where a stray kerf offset is most likely.

The two numbers also mean different things. Box CAD's kerf is the full width of
the cut. LightBurn's Kerf Offset is how far the path is moved, which is half of
that. Someone copying a value from one to the other needs to halve or double it.

Where the app says this today: the flat parts card, the notes inside an
exported LightBurn project, and the title inside an exported SVG.

Confirmed on Terry's laser on November 28, 2026: a 0.15 mm kerf in Box CAD with
no kerf offset in LightBurn cut a panel to its exact drawn size.

## Joints and joint clearance

Where one panel's edge ends against another at a corner, Box CAD cuts a finger
joint by default. The panel that ends there grows tabs one material thickness
long; the other loses notches to match and keeps the corner itself. Fingers aim
for three thicknesses wide, and there is always an odd number of them.

The Joint tool changes one joint at a time: finger or glued butt, a finger
width to aim for, or an exact count. An exact count wins over a width. Pressing
Finger again hands both back to the app.

A joint that cannot be cut as asked is made as a butt joint, and the reason is
shown in the joint's card and listed with the flat parts. The reasons so far:
the edge is shorter than three thicknesses, the count asked for would make
fingers narrower than the material is thick, or one of the panels is narrower
than twice its material's thickness. A panel that narrow cannot hold a tab one
thickness deep and have anything left, so none of its joints are cut.

The joint card can also give one joint's settings to every joint on either of
its panels, or to every joint in the design, as a single undo step.

Joint clearance is a number on the material. It widens every notch by that
much and leaves the tabs alone. Zero cuts tabs and notches the same size, which
with a correct kerf is a tight fit. A negative clearance makes notches
narrower than their tabs, for a press fit. The fit test will replace typing
this number.

## Moving, copying and snapping

Move and Copy slide a panel level with the ground. Up is typed, in the card.
The card's Right, Back and Up are how far the panel has gone since it was
picked up, so a drag can be corrected to an exact distance afterwards. All the
moves made on one panel are a single undo step.

Copy makes the copy only once the drag goes somewhere, so a stray click copies
nothing. A copy has its own outline and takes the next number in its name.

While dragging, a panel within a few pixels of lining up with another is nudged
the rest of the way, and the tag beside the pointer says how: against it, level
with it, centered on it, or one thickness in from it. A typed distance never
snaps.

Joints are worked out from where panels are. Moving a wall away from a box
removes its joints from both sides; moving it back restores them.

## Names for sizes

A panel or a sheet has a thickness, a width and a length. Height is only used
for an assembled box.

## Trial and license

Box CAD runs as a trial for 14 days from its first launch, with everything
working. After that it still opens and saves designs but does not export until a
license is entered, under the project menu's License item.

A license is a key pasted from the purchase email. It is checked on the
computer itself, with no internet connection. It never expires: it unlocks every
version released on or before its update date, for good. A version released
after that date asks for a renewal; earlier versions keep working.

Removing a license from a computer is in the same card, for moving it to
another machine.
