execute unless score #main.state bs.say-some.state matches 0 run return 0
scoreboard players set #main.state bs.say-some.state -1
tellraw @a {"text":"hi"}
execute store result score #bs.now bs.say-some.state run time query gametime
execute unless score #bs.now bs.say-some.state matches 0..2147483607 run scoreboard players set #main.state bs.say-some.state 0
execute unless score #bs.now bs.say-some.state matches 0..2147483607 run scoreboard players set #main.due bs.say-some.state 0
execute if score #bs.now bs.say-some.state matches 0..2147483607 run scoreboard players operation #main.due bs.say-some.state = #bs.now bs.say-some.state
execute if score #bs.now bs.say-some.state matches 0..2147483607 run scoreboard players add #main.due bs.say-some.state 40
execute if score #bs.now bs.say-some.state matches 0..2147483607 run scoreboard players set #main.state bs.say-some.state 1
