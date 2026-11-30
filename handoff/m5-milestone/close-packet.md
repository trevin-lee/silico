# M5 close packet: for the maintainer's veto (decided for him under his standing brief)

- The gate refuses two more redundant tangent pairs (#258's edge `tangent` beside a `tangent_on`, #498's beside a `midpoint` of its end). A file holding one needs a hand edit; `silico fmt` doesn't rewrite it. None shipped. (Fable, 2026-11-27; docs/design/m3.2-sketch-format.md, #622.)
- Revert to saved asks before dropping unsaved edits, departing from the approved prototype (behaviour follows SolidWorks; Main, 2026-11-27; #616).
- The viewport draws the approved prototype's look (#b9c0ca bodies, #101010 edges at 1.5 pt); the render worker's PNGs for agents keep the old look (#613).
