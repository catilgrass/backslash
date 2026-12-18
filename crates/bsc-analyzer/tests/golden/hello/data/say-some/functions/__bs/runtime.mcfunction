execute store result score #bs.now bs.say-some.state run time query gametime
execute if score #main.state bs.say-some.state matches 1 if score #main.due bs.say-some.state <= #bs.now bs.say-some.state run function say-some:__bs/state/main/1
