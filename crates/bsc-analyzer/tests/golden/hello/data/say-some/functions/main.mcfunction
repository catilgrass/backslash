scoreboard players set #__bs_depth bs.__runtime 1
scoreboard players set #__bs_failed bs.__runtime 0
data modify storage bs:__frames frames set value {}
execute if score #__bs_failed bs.__runtime matches 1 run return 0
execute if data storage bs:__tasks mains.say-some run return 0
execute if entity @e[tag=bs.me.say-some] run tag @e[tag=bs.me.say-some,limit=1] remove bs.me.say-some
execute if entity @e[type=minecraft:marker,tag=bs.mm.say-some] run kill @e[type=minecraft:marker,tag=bs.mm.say-some]
summon minecraft:marker ~ ~ ~ {Tags:["bs.task","bs.mm.say-some"]}
execute if entity @s run tag @s add bs.me.say-some
data modify storage bs:__tasks current set value {id:0,status:1,main:1,result_kind:0,frames:[{fn:0,state:0}]}
data modify storage bs:__tasks current.frames[0].scalars set value {}
data modify storage bs:__tasks current.frames[0].aggregates set value {}
function say-some:__bs/task/drive
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 run data modify storage bs:__tasks mains.say-some set from storage bs:__tasks current
execute if score #__bs_status bs.__tasks matches 2..3 run function say-some:__bs/task/main_cleanup
