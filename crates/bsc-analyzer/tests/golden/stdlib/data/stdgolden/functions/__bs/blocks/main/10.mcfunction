execute unless entity @e[type=minecraft:marker,tag=bsloc_stdgolden_shelf_state,distance=..0.1,limit=1] run summon minecraft:marker ~ ~ ~ {Tags:["bsloc_stdgolden_shelf_state"]}
scoreboard players add @e[type=minecraft:marker,tag=bsloc_stdgolden_shelf_state,distance=..0.1,limit=1] bs.stdgolden.l.shelf_state 0
scoreboard players operation @e[type=minecraft:marker,tag=bsloc_stdgolden_shelf_state,distance=..0.1,limit=1] bs.stdgolden.l.shelf_state = #main.__local.0 bs.stdgolden.vars
function stdgolden:__bs/blocks/main/9
