execute store result score #__bs_due bs.__tasks run data get storage bs:__tasks current.frames[0].due
execute if score #__bs_due bs.__tasks <= #__bs_now bs.__tasks run scoreboard players set #__bs_ready bs.__tasks 1
