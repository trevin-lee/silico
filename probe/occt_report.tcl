# The same in DRAW, for the OCCT report's draft.
pload ALL
pcylinder disc 75 1000
pcylinder bore 65 1000
bcut tube disc bore
foreach turn {0 90 180 270} {
  pcylinder rod 50 4000
  ttranslate rod 0 0 -2000
  trotate rod 0 0 0 0 0 1 $turn
  trotate rod 0 0 0 0 1 0 13
  ttranslate rod 0 50 500
  foreach fuzzy {0 1e-6 1e-5 1e-4 1e-3 4e-3} {
    bclearobjects
    bcleartools
    baddobjects tube
    baddtools rod
    bfuzzyvalue $fuzzy
    bfillds
    bbop r 2
    puts "P $turn $fuzzy [checkshape r] [vprops r 1e-9]"
  }
}
exit
