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

Where a panel's edge ends against the face of another, away from its edges, the
joint is tab and slot: the ending panel grows the same tabs, and they go through
slots cut in the other panel's face. A divider standing in a box gets these into
the floor and into both walls it touches. Slots take the joint clearance on all
four sides. A panel standing less than one thickness from the other's edge is
too close for slots, and is butt-jointed with that reason.

Where two upright walls turned to each other meet end to end, at a corner
that need not be square, both walls share the corner: each has fingers where
the other has gaps. Parts come off a laser with square edges, so such a corner
cannot close completely, and the rule is that nothing stands proud of the
outside of the box. At a square corner or a wider one, each finger reaches the
outside corner and the other wall is cut back a little between its own fingers
to let it past. At a sharper corner each finger stops at the other wall's
outside face. Small V-shaped gaps show between the fingers; the floor, not the
corner, holds the angle. Fingers are cut for corners from 60 to 150 degrees,
measured inside: a three-sided box to a twelve-sided one. Outside that range,
or where one wall is far thicker than the other, the corner is butt-jointed
with the reason. Each finger is narrower than its place, and each gap wider,
by half the material's clearance, so two walls of one material fit with the
same room as at any finger joint.

A turned wall is jointed to its floor with fingers along the floor's edge,
which is notched to match, as a squared-up wall is.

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

Joint clearance is the room a material gives a joint. It widens every notch by
that much and leaves the tabs alone. Zero cuts tabs and notches the same size,
which with a correct kerf is a tight fit. A negative clearance makes notches
narrower than their tabs. Each material has three, one for each fit a joint
can have, and the fit test sets them: see "Fit: press, snug and loose".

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

## Floors, walls and how they hold together

The Floor tool draws a flat panel named as a floor. The Walls tool raises walls
on a floor: press the floor and drag up for a wall on every edge that has none,
or press one edge for a single wall. The height typed is the box height, from
the floor's underside to the top of the walls, as in the Box tool.

A wall raised this way, or made by the Box tool, stands on its floor and holds
on to it. Walls on the front and back edges run the floor's full width; walls
on the left and right fit between whichever of those are there, and make room
when one is added or take the space back when one is deleted.

The floor leads and the walls follow. Resize or move the floor and its walls
go with it, so moving the floor moves the whole box. A change to an attached
wall is passed to the floor: moving a wall outward, or pulling one of its
ends, moves the floor's edge, and the neighbouring walls follow. Pulling a
wall's top edge changes only that wall. A wall cannot be lifted off its floor
or slid along it. Changing the material's thickness rebuilds the box around
the same outside.

Deleting a floor frees its walls. A copy of a wall is free from the start.
Boxes saved before this was built open as five separate panels.

### Polygon boxes

The Polygon box tool draws an open box with from 3 to 12 equal sides: a floor
and a wall on every edge. Press where the middle of the box goes and drag
outward for its size, then press the box and drag up or down for its height.
One side always lies along the front. Its card has:

- **Sides.** Type a number from 3 to 12, before drawing or while the box is
  still open. The box is drawn again with that many sides, as big across its
  corners and in the same place.
- **Side length, Box width and Box length.** Outside sizes; each sets the
  other two, so type whichever is known. Box width is the box's reach from
  left to right. Box length runs from the front side straight across to the
  back: to the opposite side when the number of sides is even, and to the
  opposite corner when it is odd. That is what calipers measure with the
  front side against one jaw.
- **Box height.** From the floor's underside to the top of the walls.

Done finishes the box as one undo step. Afterwards, select its floor: the
floor's card has the same three sizes, and typing one resizes the box about
its middle, with the walls following. The number of sides cannot be changed
once the box is finished; delete it and draw another. Box height is changed
by pulling a wall's top edge, or for all walls with the Walls tool's card
while they are being raised.

A polygon box with four sides is an ordinary square box: its floor is a
rectangle, so its walls keep the rectangle's rule and can be pulled.

### Floors that are not rectangles

A floor can have any outline, and the Walls tool raises a wall on any of its
straight edges: press the floor for all of them, or one edge for one wall. A
curved edge cannot carry a wall yet. Apart from the Polygon box tool, no tool
in the app draws such a floor yet; sketching will.

These walls are named Wall 1, Wall 2 and so on, round the floor. Each stands
on the floor with its outside face level with the floor's edge, so the box's
outside sizes are the floor's.

At a corner of the floor two walls are treated alike. Neither runs past the
other: each stops where its inside face meets the other's, and the joint
between them shares the corner. This is so at a square corner of such a floor
too, and at an inside corner, as an L-shaped floor has. A wall with no
neighbour on the next edge runs to the corner. Walls round a floor of equal
sides are all cut alike.

The floor still leads. Move it and the box moves; make it thicker and the
walls get shorter by as much, so the box keeps its height. Give one wall a
thicker material and its neighbours shorten to make room for it.

What cannot be done yet:

- A wall on such a floor cannot be pulled in or out, or by its ends. On a
  rectangle that moves the floor's edge; here it would bend the floor out of
  shape. The app refuses and says so. Pulling the wall's top edge still
  changes its height, and the box height can be typed for all of them.
- Such a floor cannot be resized in the app, unless it is a polygon box's:
  see above.
- A divider can only stand against a wall that is squared up with the grid.
  Pressing a turned wall with the Divider tool is refused, with that reason.

## Dividers

The Divider tool stands a divider against the wall that is pressed, reaching
across to the nearest panel that faces it. That can be the opposite wall or
another divider, so a short divider can run from a wall to a divider, or
between two dividers. Dragging on slides it along the wall before it is let go.

A divider holds on to the two panels it runs between. It stays as long as the
gap between them, stands as low as they do, and keeps its place along them.
When the box changes size it keeps one of two things, shown in its card: its
distance from the front or the left, or its share of the space. Sliding it to
the middle, or to a third, quarter, fifth or sixth, snaps and keeps the share;
anywhere else keeps the distance. Either can be chosen in the card afterwards,
and the distance can be typed.

A divider can only slide along its walls and change height at its top edge.
Deleting either panel it runs between frees it where it stands. A copy of a
divider is held between the same two panels.

The Divider tool's card chooses how far a new divider reaches: to the next
panel it meets, or all the way to the far wall. One that reaches all the way
crosses any dividers between and is joined to each with a half-lap: both are
slotted half way, one from above and one from below, and slide together. The
earlier divider is slotted from above, so the later one drops onto it. The
Joint tool's card for a crossing says which is which and can swap them.

The divider slotted from below gives up any floor tab that would stand in or
right beside its slot, and the floor loses the matching slot. The joint card
still shows the number of tabs it would have had.

## Several materials in one design

A design starts with one material and can have as many as the build needs:
3 mm birch walls on a 6 mm MDF floor, say.

Open the material card from the Material button in the bar at the bottom.

- The Material list at the top picks which material the card shows. New
  panels, boxes, walls and dividers are drawn in the one shown, and the bar at
  the bottom names it.
- Add material adds a copy of the one shown, ready to rename and re-measure.
- Delete takes the material shown out of the design. It is refused while any
  panel is cut from it, and a design always keeps at least one.
- Two materials cannot share a name, because each material's parts are laid
  out on its own sheets and the sheets are told apart by name.

To cut a panel from another material, select it and choose from the Material
list in its card. With several panels selected the card shows what they share,
and the list sets them all as one undo step.

A panel thickens from the face it was drawn on. A box's walls are drawn on its
outside faces, so a thicker wall grows inward and the box's outside width and
length hold; the walls that fit between it get shorter to suit. A floor grows
upward from the ground, and the walls and dividers standing on it get shorter
by the same amount, so the box stays as tall as it was. A thinner floor makes
them taller. This holds whether the floor is given another material or its
material is re-measured. A floor as thick as the box is tall is refused.

Where two thicknesses meet, each side is sized by the other: a tab is as long
as the panel it goes into is thick, and a notch or slot is as wide as the
panel it takes. Fingers are counted from the thicker of the two.

Flat parts shows a sheet, or several, for each material, and export writes
them as separate files.

## Fit: press, snug and loose

Each material says how much extra room a joint needs for each of three fits:

- Press: tapped together, and stays together without glue.
- Snug: pushed together by hand, with no play. Every joint is snug unless
  another fit is chosen for it.
- Loose: drops together easily, for parts that come apart again.

The room is in the material card under Fit. It is added to the width of every
notch and slot cut for a joint of that fit; tabs and fingers stay as drawn. A
negative number makes a joint tighter than drawn.

To give a joint another fit, pick it with the Joint tool and choose Press,
Snug or Loose in its card. The buttons under "Use these settings for" give the
same fit, with the rest of the joint's settings, to other joints. Where two
materials meet, the room comes from the material the notch or slot is cut in.

## The fit test

The fit test finds a material's kerf and its snug fit from one small cut. It
is in the material card under Fit.

1. Measure the sheet with calipers and type its thickness first: the strip is
   drawn for that thickness.
2. Save the strip, as SVG or for LightBurn, and cut it from that material with
   kerf offset off in the laser software. The strip is cut exactly as drawn,
   because the kerf is what it measures. Two pieces come out: the strip, with
   two rows of slots, and a small key with a tab.
3. Top row, nine slots: push the tab into the slots across its width, starting
   at the end of the strip with the cut-off corner, where the slots are
   tightest. Choose the first slot it goes into with a firm push. This gives
   the kerf.
4. Bottom row, thirteen slots: turn the key a quarter turn, so the tab goes in
   through its thickness, and do the same. This gives the snug fit.
5. Apply fit test. The kerf and the snug fit are set, and press and loose are
   set one step, 0.05 mm, either side of snug. All of it is one undo step, and
   any of the three can be typed over afterward.

Small notches in the strip's long edges mark the fifth slot of the top row and
the fifth and tenth of the bottom row, to make counting easier.

Either row can be left at "Not tried"; only the rows chosen are applied. If
the kerf row is left out, the bottom row is worked out with the kerf already
typed. Cut a new strip after changing the thickness, and for each material.

## Nesting

Flat parts shows every part where it will be cut. Parts are nested for each
material on as few sheets as the app can manage, or on areas the size of the
laser bed where that is smaller.

- Parts are packed by their bounding rectangles, with 3 mm between them and
  at the sheet's edges. Fingers of neighbouring parts do not mesh.
- A part stays the way it was drawn unless turning parts a quarter turn saves
  a sheet, or is the only way a part fits. Grain direction is not taken into
  account yet.
- The same design always gives the same layout.
- Export writes one file per sheet.

## A part too big to cut

A part that fits its sheet, or the laser bed's reach, neither way round is
shown on its own in Flat parts with a warning. Export then stops before
asking for a file, names the part and the area it has to fit, and offers to
open the material card. Nothing is exported, not even the parts that fit, and
a part is never cut down to fit.

To make room: make the part smaller, type a larger sheet size for its
material, or type a larger laser bed.

## The laser bed

The laser's bed size is a setting of the machine, not of a design or a
material. It is in the material card under Laser bed, and it is kept on this
computer for every design. It is not saved in the project and is not an undo
step.

Type the bed's width and length. Parts are then laid out on the smaller of the
bed and each material's sheet: a 600 × 400 mm sheet on a 300 × 200 mm bed is
laid out, and exported, as 300 × 200 mm areas, as many as the parts need. Flat
parts says so under each one. A bed larger than the sheet changes nothing.

The bed can be typed either way round. If turning the sheet a quarter turn on
the bed reaches more of it, the layout assumes it is turned.

A part too large for the area is shown on its own with a warning, and is never
cut down to fit. No limit goes back to laying parts out on whole sheets.

A project opened on another computer is laid out for that computer's laser.

## The materials library

The library is a list of materials kept on this computer, for any design to
use. It is at the bottom of the material card, under Library.

- Save to library keeps a copy of the material shown. If the library already
  has one of that name, it is updated.
- Add copies a library material into the design. If the design already has a
  material of that name, the copy gets a number.
- The cross removes a material from the library, after asking. There is no
  undo for the library.

A design keeps its own copy of every material it uses. Re-measuring a material
in the library never changes an old project, and re-measuring it in a project
does not change the library until it is saved there again.

## Selecting several panels and the parts list

Tap a panel to select it. Hold Shift and tap another to add it to the
selection; Shift and tap a selected panel to take it out. Tapping empty ground
clears the selection. With several panels selected the bar at the bottom shows
how many, and Delete removes them all as one step that a single undo brings
back.

The Parts button at the top right opens the parts list: every panel by name,
with its width and length. In each row:

- The tick box adds the panel to the selection or takes it out. It does what
  Shift does, without a keyboard.
- Tapping the name selects that panel alone.
- The eye hides the panel from the 3D view, to see or reach what is behind it.
  A hidden panel is still part of the design: it keeps its joints, it is still
  in the flat parts and it is still cut. Hiding is not saved with the project
  and is not an undo step.
- The pencil renames the panel. Enter keeps the new name, Escape gives it up.
  Two panels cannot share a name.

With several panels selected, the Move tool moves them together: drag any one
of them. The one being dragged is the one that snaps. Walls that stand on a
floor and dividers follow what holds them, so selecting a floor and moving it
takes its walls along as before. Dragging a wall or divider that is held moves
only that one, by its own rules. Copy still copies one panel at a time.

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
