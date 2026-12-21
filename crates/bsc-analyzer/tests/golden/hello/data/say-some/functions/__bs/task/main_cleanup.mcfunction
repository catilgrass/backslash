execute if entity @e[type=minecraft:marker,tag=bs.mm.say-some] run kill @e[type=minecraft:marker,tag=bs.mm.say-some]
execute if entity @e[tag=bs.me.say-some] run tag @e[tag=bs.me.say-some,limit=1] remove bs.me.say-some
data remove storage bs:__tasks mains.say-some
