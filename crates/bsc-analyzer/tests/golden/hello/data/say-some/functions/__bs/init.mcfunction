scoreboard objectives add bs.say-some.vars dummy
scoreboard objectives add bs.__runtime dummy
scoreboard players set #__bs_depth bs.__runtime 0
scoreboard players set #__bs_failed bs.__runtime 0
scoreboard objectives add bs.__tasks dummy
scoreboard players set #__bs_active bs.__tasks 0
data modify storage bs:__tasks current set value {}
data modify storage bs:__tasks peek set value {}
data modify storage bs:__tasks new_frame set value {}
data modify storage bs:__tasks saved set value []
data modify storage bs:__tasks mains set value {}
scoreboard players set #__bs_dir bs.__tasks 0
scoreboard players set #__bs_shape bs.__tasks 0
scoreboard players set #__bs_handle bs.__tasks 0
scoreboard players set #__bs_dyn_slot bs.__tasks 0
data remove storage bs:__task_work item
data remove storage bs:__task_work cur
data modify storage bs:__task_work q set value []
data remove storage bs:__task_work iter
data modify storage bs:__task_work saved set value []
data remove storage bs:__task_work drop
execute if entity @e[type=minecraft:marker,tag=bs.task] run kill @e[type=minecraft:marker,tag=bs.task]
execute if entity @e[tag=bs.te.1] run tag @e[tag=bs.te.1,limit=1] remove bs.te.1
data remove storage bs:__tasks t1
scoreboard players set #__bs_ref.1 bs.__tasks 0
execute if entity @e[tag=bs.te.2] run tag @e[tag=bs.te.2,limit=1] remove bs.te.2
data remove storage bs:__tasks t2
scoreboard players set #__bs_ref.2 bs.__tasks 0
execute if entity @e[tag=bs.te.3] run tag @e[tag=bs.te.3,limit=1] remove bs.te.3
data remove storage bs:__tasks t3
scoreboard players set #__bs_ref.3 bs.__tasks 0
execute if entity @e[tag=bs.te.4] run tag @e[tag=bs.te.4,limit=1] remove bs.te.4
data remove storage bs:__tasks t4
scoreboard players set #__bs_ref.4 bs.__tasks 0
execute if entity @e[tag=bs.te.5] run tag @e[tag=bs.te.5,limit=1] remove bs.te.5
data remove storage bs:__tasks t5
scoreboard players set #__bs_ref.5 bs.__tasks 0
execute if entity @e[tag=bs.te.6] run tag @e[tag=bs.te.6,limit=1] remove bs.te.6
data remove storage bs:__tasks t6
scoreboard players set #__bs_ref.6 bs.__tasks 0
execute if entity @e[tag=bs.te.7] run tag @e[tag=bs.te.7,limit=1] remove bs.te.7
data remove storage bs:__tasks t7
scoreboard players set #__bs_ref.7 bs.__tasks 0
execute if entity @e[tag=bs.te.8] run tag @e[tag=bs.te.8,limit=1] remove bs.te.8
data remove storage bs:__tasks t8
scoreboard players set #__bs_ref.8 bs.__tasks 0
execute if entity @e[tag=bs.te.9] run tag @e[tag=bs.te.9,limit=1] remove bs.te.9
data remove storage bs:__tasks t9
scoreboard players set #__bs_ref.9 bs.__tasks 0
execute if entity @e[tag=bs.te.10] run tag @e[tag=bs.te.10,limit=1] remove bs.te.10
data remove storage bs:__tasks t10
scoreboard players set #__bs_ref.10 bs.__tasks 0
execute if entity @e[tag=bs.te.11] run tag @e[tag=bs.te.11,limit=1] remove bs.te.11
data remove storage bs:__tasks t11
scoreboard players set #__bs_ref.11 bs.__tasks 0
execute if entity @e[tag=bs.te.12] run tag @e[tag=bs.te.12,limit=1] remove bs.te.12
data remove storage bs:__tasks t12
scoreboard players set #__bs_ref.12 bs.__tasks 0
execute if entity @e[tag=bs.te.13] run tag @e[tag=bs.te.13,limit=1] remove bs.te.13
data remove storage bs:__tasks t13
scoreboard players set #__bs_ref.13 bs.__tasks 0
execute if entity @e[tag=bs.te.14] run tag @e[tag=bs.te.14,limit=1] remove bs.te.14
data remove storage bs:__tasks t14
scoreboard players set #__bs_ref.14 bs.__tasks 0
execute if entity @e[tag=bs.te.15] run tag @e[tag=bs.te.15,limit=1] remove bs.te.15
data remove storage bs:__tasks t15
scoreboard players set #__bs_ref.15 bs.__tasks 0
execute if entity @e[tag=bs.te.16] run tag @e[tag=bs.te.16,limit=1] remove bs.te.16
data remove storage bs:__tasks t16
scoreboard players set #__bs_ref.16 bs.__tasks 0
execute if entity @e[tag=bs.te.17] run tag @e[tag=bs.te.17,limit=1] remove bs.te.17
data remove storage bs:__tasks t17
scoreboard players set #__bs_ref.17 bs.__tasks 0
execute if entity @e[tag=bs.te.18] run tag @e[tag=bs.te.18,limit=1] remove bs.te.18
data remove storage bs:__tasks t18
scoreboard players set #__bs_ref.18 bs.__tasks 0
execute if entity @e[tag=bs.te.19] run tag @e[tag=bs.te.19,limit=1] remove bs.te.19
data remove storage bs:__tasks t19
scoreboard players set #__bs_ref.19 bs.__tasks 0
execute if entity @e[tag=bs.te.20] run tag @e[tag=bs.te.20,limit=1] remove bs.te.20
data remove storage bs:__tasks t20
scoreboard players set #__bs_ref.20 bs.__tasks 0
execute if entity @e[tag=bs.te.21] run tag @e[tag=bs.te.21,limit=1] remove bs.te.21
data remove storage bs:__tasks t21
scoreboard players set #__bs_ref.21 bs.__tasks 0
execute if entity @e[tag=bs.te.22] run tag @e[tag=bs.te.22,limit=1] remove bs.te.22
data remove storage bs:__tasks t22
scoreboard players set #__bs_ref.22 bs.__tasks 0
execute if entity @e[tag=bs.te.23] run tag @e[tag=bs.te.23,limit=1] remove bs.te.23
data remove storage bs:__tasks t23
scoreboard players set #__bs_ref.23 bs.__tasks 0
execute if entity @e[tag=bs.te.24] run tag @e[tag=bs.te.24,limit=1] remove bs.te.24
data remove storage bs:__tasks t24
scoreboard players set #__bs_ref.24 bs.__tasks 0
execute if entity @e[tag=bs.te.25] run tag @e[tag=bs.te.25,limit=1] remove bs.te.25
data remove storage bs:__tasks t25
scoreboard players set #__bs_ref.25 bs.__tasks 0
execute if entity @e[tag=bs.te.26] run tag @e[tag=bs.te.26,limit=1] remove bs.te.26
data remove storage bs:__tasks t26
scoreboard players set #__bs_ref.26 bs.__tasks 0
execute if entity @e[tag=bs.te.27] run tag @e[tag=bs.te.27,limit=1] remove bs.te.27
data remove storage bs:__tasks t27
scoreboard players set #__bs_ref.27 bs.__tasks 0
execute if entity @e[tag=bs.te.28] run tag @e[tag=bs.te.28,limit=1] remove bs.te.28
data remove storage bs:__tasks t28
scoreboard players set #__bs_ref.28 bs.__tasks 0
execute if entity @e[tag=bs.te.29] run tag @e[tag=bs.te.29,limit=1] remove bs.te.29
data remove storage bs:__tasks t29
scoreboard players set #__bs_ref.29 bs.__tasks 0
execute if entity @e[tag=bs.te.30] run tag @e[tag=bs.te.30,limit=1] remove bs.te.30
data remove storage bs:__tasks t30
scoreboard players set #__bs_ref.30 bs.__tasks 0
execute if entity @e[tag=bs.te.31] run tag @e[tag=bs.te.31,limit=1] remove bs.te.31
data remove storage bs:__tasks t31
scoreboard players set #__bs_ref.31 bs.__tasks 0
execute if entity @e[tag=bs.te.32] run tag @e[tag=bs.te.32,limit=1] remove bs.te.32
data remove storage bs:__tasks t32
scoreboard players set #__bs_ref.32 bs.__tasks 0
execute if entity @e[tag=bs.te.33] run tag @e[tag=bs.te.33,limit=1] remove bs.te.33
data remove storage bs:__tasks t33
scoreboard players set #__bs_ref.33 bs.__tasks 0
execute if entity @e[tag=bs.te.34] run tag @e[tag=bs.te.34,limit=1] remove bs.te.34
data remove storage bs:__tasks t34
scoreboard players set #__bs_ref.34 bs.__tasks 0
execute if entity @e[tag=bs.te.35] run tag @e[tag=bs.te.35,limit=1] remove bs.te.35
data remove storage bs:__tasks t35
scoreboard players set #__bs_ref.35 bs.__tasks 0
execute if entity @e[tag=bs.te.36] run tag @e[tag=bs.te.36,limit=1] remove bs.te.36
data remove storage bs:__tasks t36
scoreboard players set #__bs_ref.36 bs.__tasks 0
execute if entity @e[tag=bs.te.37] run tag @e[tag=bs.te.37,limit=1] remove bs.te.37
data remove storage bs:__tasks t37
scoreboard players set #__bs_ref.37 bs.__tasks 0
execute if entity @e[tag=bs.te.38] run tag @e[tag=bs.te.38,limit=1] remove bs.te.38
data remove storage bs:__tasks t38
scoreboard players set #__bs_ref.38 bs.__tasks 0
execute if entity @e[tag=bs.te.39] run tag @e[tag=bs.te.39,limit=1] remove bs.te.39
data remove storage bs:__tasks t39
scoreboard players set #__bs_ref.39 bs.__tasks 0
execute if entity @e[tag=bs.te.40] run tag @e[tag=bs.te.40,limit=1] remove bs.te.40
data remove storage bs:__tasks t40
scoreboard players set #__bs_ref.40 bs.__tasks 0
execute if entity @e[tag=bs.te.41] run tag @e[tag=bs.te.41,limit=1] remove bs.te.41
data remove storage bs:__tasks t41
scoreboard players set #__bs_ref.41 bs.__tasks 0
execute if entity @e[tag=bs.te.42] run tag @e[tag=bs.te.42,limit=1] remove bs.te.42
data remove storage bs:__tasks t42
scoreboard players set #__bs_ref.42 bs.__tasks 0
execute if entity @e[tag=bs.te.43] run tag @e[tag=bs.te.43,limit=1] remove bs.te.43
data remove storage bs:__tasks t43
scoreboard players set #__bs_ref.43 bs.__tasks 0
execute if entity @e[tag=bs.te.44] run tag @e[tag=bs.te.44,limit=1] remove bs.te.44
data remove storage bs:__tasks t44
scoreboard players set #__bs_ref.44 bs.__tasks 0
execute if entity @e[tag=bs.te.45] run tag @e[tag=bs.te.45,limit=1] remove bs.te.45
data remove storage bs:__tasks t45
scoreboard players set #__bs_ref.45 bs.__tasks 0
execute if entity @e[tag=bs.te.46] run tag @e[tag=bs.te.46,limit=1] remove bs.te.46
data remove storage bs:__tasks t46
scoreboard players set #__bs_ref.46 bs.__tasks 0
execute if entity @e[tag=bs.te.47] run tag @e[tag=bs.te.47,limit=1] remove bs.te.47
data remove storage bs:__tasks t47
scoreboard players set #__bs_ref.47 bs.__tasks 0
execute if entity @e[tag=bs.te.48] run tag @e[tag=bs.te.48,limit=1] remove bs.te.48
data remove storage bs:__tasks t48
scoreboard players set #__bs_ref.48 bs.__tasks 0
execute if entity @e[tag=bs.te.49] run tag @e[tag=bs.te.49,limit=1] remove bs.te.49
data remove storage bs:__tasks t49
scoreboard players set #__bs_ref.49 bs.__tasks 0
execute if entity @e[tag=bs.te.50] run tag @e[tag=bs.te.50,limit=1] remove bs.te.50
data remove storage bs:__tasks t50
scoreboard players set #__bs_ref.50 bs.__tasks 0
execute if entity @e[tag=bs.te.51] run tag @e[tag=bs.te.51,limit=1] remove bs.te.51
data remove storage bs:__tasks t51
scoreboard players set #__bs_ref.51 bs.__tasks 0
execute if entity @e[tag=bs.te.52] run tag @e[tag=bs.te.52,limit=1] remove bs.te.52
data remove storage bs:__tasks t52
scoreboard players set #__bs_ref.52 bs.__tasks 0
execute if entity @e[tag=bs.te.53] run tag @e[tag=bs.te.53,limit=1] remove bs.te.53
data remove storage bs:__tasks t53
scoreboard players set #__bs_ref.53 bs.__tasks 0
execute if entity @e[tag=bs.te.54] run tag @e[tag=bs.te.54,limit=1] remove bs.te.54
data remove storage bs:__tasks t54
scoreboard players set #__bs_ref.54 bs.__tasks 0
execute if entity @e[tag=bs.te.55] run tag @e[tag=bs.te.55,limit=1] remove bs.te.55
data remove storage bs:__tasks t55
scoreboard players set #__bs_ref.55 bs.__tasks 0
execute if entity @e[tag=bs.te.56] run tag @e[tag=bs.te.56,limit=1] remove bs.te.56
data remove storage bs:__tasks t56
scoreboard players set #__bs_ref.56 bs.__tasks 0
execute if entity @e[tag=bs.te.57] run tag @e[tag=bs.te.57,limit=1] remove bs.te.57
data remove storage bs:__tasks t57
scoreboard players set #__bs_ref.57 bs.__tasks 0
execute if entity @e[tag=bs.te.58] run tag @e[tag=bs.te.58,limit=1] remove bs.te.58
data remove storage bs:__tasks t58
scoreboard players set #__bs_ref.58 bs.__tasks 0
execute if entity @e[tag=bs.te.59] run tag @e[tag=bs.te.59,limit=1] remove bs.te.59
data remove storage bs:__tasks t59
scoreboard players set #__bs_ref.59 bs.__tasks 0
execute if entity @e[tag=bs.te.60] run tag @e[tag=bs.te.60,limit=1] remove bs.te.60
data remove storage bs:__tasks t60
scoreboard players set #__bs_ref.60 bs.__tasks 0
execute if entity @e[tag=bs.te.61] run tag @e[tag=bs.te.61,limit=1] remove bs.te.61
data remove storage bs:__tasks t61
scoreboard players set #__bs_ref.61 bs.__tasks 0
execute if entity @e[tag=bs.te.62] run tag @e[tag=bs.te.62,limit=1] remove bs.te.62
data remove storage bs:__tasks t62
scoreboard players set #__bs_ref.62 bs.__tasks 0
execute if entity @e[tag=bs.te.63] run tag @e[tag=bs.te.63,limit=1] remove bs.te.63
data remove storage bs:__tasks t63
scoreboard players set #__bs_ref.63 bs.__tasks 0
execute if entity @e[tag=bs.te.64] run tag @e[tag=bs.te.64,limit=1] remove bs.te.64
data remove storage bs:__tasks t64
scoreboard players set #__bs_ref.64 bs.__tasks 0
execute if entity @e[tag=bs.te.65] run tag @e[tag=bs.te.65,limit=1] remove bs.te.65
data remove storage bs:__tasks t65
scoreboard players set #__bs_ref.65 bs.__tasks 0
execute if entity @e[tag=bs.te.66] run tag @e[tag=bs.te.66,limit=1] remove bs.te.66
data remove storage bs:__tasks t66
scoreboard players set #__bs_ref.66 bs.__tasks 0
execute if entity @e[tag=bs.te.67] run tag @e[tag=bs.te.67,limit=1] remove bs.te.67
data remove storage bs:__tasks t67
scoreboard players set #__bs_ref.67 bs.__tasks 0
execute if entity @e[tag=bs.te.68] run tag @e[tag=bs.te.68,limit=1] remove bs.te.68
data remove storage bs:__tasks t68
scoreboard players set #__bs_ref.68 bs.__tasks 0
execute if entity @e[tag=bs.te.69] run tag @e[tag=bs.te.69,limit=1] remove bs.te.69
data remove storage bs:__tasks t69
scoreboard players set #__bs_ref.69 bs.__tasks 0
execute if entity @e[tag=bs.te.70] run tag @e[tag=bs.te.70,limit=1] remove bs.te.70
data remove storage bs:__tasks t70
scoreboard players set #__bs_ref.70 bs.__tasks 0
execute if entity @e[tag=bs.te.71] run tag @e[tag=bs.te.71,limit=1] remove bs.te.71
data remove storage bs:__tasks t71
scoreboard players set #__bs_ref.71 bs.__tasks 0
execute if entity @e[tag=bs.te.72] run tag @e[tag=bs.te.72,limit=1] remove bs.te.72
data remove storage bs:__tasks t72
scoreboard players set #__bs_ref.72 bs.__tasks 0
execute if entity @e[tag=bs.te.73] run tag @e[tag=bs.te.73,limit=1] remove bs.te.73
data remove storage bs:__tasks t73
scoreboard players set #__bs_ref.73 bs.__tasks 0
execute if entity @e[tag=bs.te.74] run tag @e[tag=bs.te.74,limit=1] remove bs.te.74
data remove storage bs:__tasks t74
scoreboard players set #__bs_ref.74 bs.__tasks 0
execute if entity @e[tag=bs.te.75] run tag @e[tag=bs.te.75,limit=1] remove bs.te.75
data remove storage bs:__tasks t75
scoreboard players set #__bs_ref.75 bs.__tasks 0
execute if entity @e[tag=bs.te.76] run tag @e[tag=bs.te.76,limit=1] remove bs.te.76
data remove storage bs:__tasks t76
scoreboard players set #__bs_ref.76 bs.__tasks 0
execute if entity @e[tag=bs.te.77] run tag @e[tag=bs.te.77,limit=1] remove bs.te.77
data remove storage bs:__tasks t77
scoreboard players set #__bs_ref.77 bs.__tasks 0
execute if entity @e[tag=bs.te.78] run tag @e[tag=bs.te.78,limit=1] remove bs.te.78
data remove storage bs:__tasks t78
scoreboard players set #__bs_ref.78 bs.__tasks 0
execute if entity @e[tag=bs.te.79] run tag @e[tag=bs.te.79,limit=1] remove bs.te.79
data remove storage bs:__tasks t79
scoreboard players set #__bs_ref.79 bs.__tasks 0
execute if entity @e[tag=bs.te.80] run tag @e[tag=bs.te.80,limit=1] remove bs.te.80
data remove storage bs:__tasks t80
scoreboard players set #__bs_ref.80 bs.__tasks 0
execute if entity @e[tag=bs.te.81] run tag @e[tag=bs.te.81,limit=1] remove bs.te.81
data remove storage bs:__tasks t81
scoreboard players set #__bs_ref.81 bs.__tasks 0
execute if entity @e[tag=bs.te.82] run tag @e[tag=bs.te.82,limit=1] remove bs.te.82
data remove storage bs:__tasks t82
scoreboard players set #__bs_ref.82 bs.__tasks 0
execute if entity @e[tag=bs.te.83] run tag @e[tag=bs.te.83,limit=1] remove bs.te.83
data remove storage bs:__tasks t83
scoreboard players set #__bs_ref.83 bs.__tasks 0
execute if entity @e[tag=bs.te.84] run tag @e[tag=bs.te.84,limit=1] remove bs.te.84
data remove storage bs:__tasks t84
scoreboard players set #__bs_ref.84 bs.__tasks 0
execute if entity @e[tag=bs.te.85] run tag @e[tag=bs.te.85,limit=1] remove bs.te.85
data remove storage bs:__tasks t85
scoreboard players set #__bs_ref.85 bs.__tasks 0
execute if entity @e[tag=bs.te.86] run tag @e[tag=bs.te.86,limit=1] remove bs.te.86
data remove storage bs:__tasks t86
scoreboard players set #__bs_ref.86 bs.__tasks 0
execute if entity @e[tag=bs.te.87] run tag @e[tag=bs.te.87,limit=1] remove bs.te.87
data remove storage bs:__tasks t87
scoreboard players set #__bs_ref.87 bs.__tasks 0
execute if entity @e[tag=bs.te.88] run tag @e[tag=bs.te.88,limit=1] remove bs.te.88
data remove storage bs:__tasks t88
scoreboard players set #__bs_ref.88 bs.__tasks 0
execute if entity @e[tag=bs.te.89] run tag @e[tag=bs.te.89,limit=1] remove bs.te.89
data remove storage bs:__tasks t89
scoreboard players set #__bs_ref.89 bs.__tasks 0
execute if entity @e[tag=bs.te.90] run tag @e[tag=bs.te.90,limit=1] remove bs.te.90
data remove storage bs:__tasks t90
scoreboard players set #__bs_ref.90 bs.__tasks 0
execute if entity @e[tag=bs.te.91] run tag @e[tag=bs.te.91,limit=1] remove bs.te.91
data remove storage bs:__tasks t91
scoreboard players set #__bs_ref.91 bs.__tasks 0
execute if entity @e[tag=bs.te.92] run tag @e[tag=bs.te.92,limit=1] remove bs.te.92
data remove storage bs:__tasks t92
scoreboard players set #__bs_ref.92 bs.__tasks 0
execute if entity @e[tag=bs.te.93] run tag @e[tag=bs.te.93,limit=1] remove bs.te.93
data remove storage bs:__tasks t93
scoreboard players set #__bs_ref.93 bs.__tasks 0
execute if entity @e[tag=bs.te.94] run tag @e[tag=bs.te.94,limit=1] remove bs.te.94
data remove storage bs:__tasks t94
scoreboard players set #__bs_ref.94 bs.__tasks 0
execute if entity @e[tag=bs.te.95] run tag @e[tag=bs.te.95,limit=1] remove bs.te.95
data remove storage bs:__tasks t95
scoreboard players set #__bs_ref.95 bs.__tasks 0
execute if entity @e[tag=bs.te.96] run tag @e[tag=bs.te.96,limit=1] remove bs.te.96
data remove storage bs:__tasks t96
scoreboard players set #__bs_ref.96 bs.__tasks 0
execute if entity @e[tag=bs.me.say-some] run tag @e[tag=bs.me.say-some,limit=1] remove bs.me.say-some
