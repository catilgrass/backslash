data remove storage bs:__tasks current.ready
scoreboard players set #__bs_status bs.__tasks 0
execute if data storage bs:__tasks current.status run execute store result score #__bs_status bs.__tasks run data get storage bs:__tasks current.status
execute if score #__bs_status bs.__tasks matches 1 run execute store result score #__bs_dyn_slot bs.__tasks run data get storage bs:__tasks current.id
execute if score #__bs_status bs.__tasks matches 1 run function say-some:__bs/task/save_slot
execute if score #__bs_status bs.__tasks matches 2..3 run scoreboard players remove #__bs_active bs.__tasks 1
execute if score #__bs_status bs.__tasks matches 2..3 run execute store result score #__bs_dyn_slot bs.__tasks run data get storage bs:__tasks current.id
execute if score #__bs_status bs.__tasks matches 2..3 run function say-some:__bs/task/cleanup_context
execute if score #__bs_status bs.__tasks matches 2..3 run scoreboard players set #__bs_refs bs.__tasks 0
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 1 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.1 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 2 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.2 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 3 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.3 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 4 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.4 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 5 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.5 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 6 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.6 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 7 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.7 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 8 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.8 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 9 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.9 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 10 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.10 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 11 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.11 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 12 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.12 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 13 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.13 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 14 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.14 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 15 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.15 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 16 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.16 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 17 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.17 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 18 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.18 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 19 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.19 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 20 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.20 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 21 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.21 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 22 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.22 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 23 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.23 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 24 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.24 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 25 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.25 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 26 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.26 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 27 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.27 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 28 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.28 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 29 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.29 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 30 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.30 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 31 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.31 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 32 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.32 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 33 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.33 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 34 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.34 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 35 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.35 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 36 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.36 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 37 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.37 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 38 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.38 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 39 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.39 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 40 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.40 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 41 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.41 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 42 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.42 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 43 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.43 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 44 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.44 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 45 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.45 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 46 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.46 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 47 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.47 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 48 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.48 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 49 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.49 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 50 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.50 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 51 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.51 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 52 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.52 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 53 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.53 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 54 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.54 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 55 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.55 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 56 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.56 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 57 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.57 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 58 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.58 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 59 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.59 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 60 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.60 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 61 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.61 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 62 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.62 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 63 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.63 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 64 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.64 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 65 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.65 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 66 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.66 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 67 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.67 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 68 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.68 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 69 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.69 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 70 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.70 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 71 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.71 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 72 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.72 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 73 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.73 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 74 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.74 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 75 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.75 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 76 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.76 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 77 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.77 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 78 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.78 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 79 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.79 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 80 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.80 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 81 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.81 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 82 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.82 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 83 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.83 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 84 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.84 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 85 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.85 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 86 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.86 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 87 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.87 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 88 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.88 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 89 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.89 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 90 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.90 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 91 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.91 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 92 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.92 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 93 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.93 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 94 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.94 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 95 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.95 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_dyn_slot bs.__tasks matches 96 run scoreboard players operation #__bs_refs bs.__tasks = #__bs_ref.96 bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches 1.. run function say-some:__bs/task/save_slot
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run data modify storage bs:__task_work saved insert 0 value {}
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__task_work cur run data modify storage bs:__task_work saved[0].cur set from storage bs:__task_work cur
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__task_work q run data modify storage bs:__task_work saved[0].q set from storage bs:__task_work q
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run execute store result storage bs:__task_work saved[0].dir int 1 run scoreboard players get #__bs_dir bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run execute store result storage bs:__task_work saved[0].dyn int 1 run scoreboard players get #__bs_dyn_slot bs.__tasks
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run data remove storage bs:__task_work item
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run scoreboard players set #__bs_dir bs.__tasks 0
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run scoreboard players set #__bs_shape bs.__tasks 0
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run execute store result score #__bs_shape bs.__tasks run data get storage bs:__tasks current.result_shape
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_scalar run data modify storage bs:__task_work item set from storage bs:__tasks current.result_scalar
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_aggregate run data modify storage bs:__task_work item set from storage bs:__tasks current.result_aggregate
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__task_work item run function say-some:__bs/task/apply_shape
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run data remove storage bs:__task_work cur
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__task_work saved[0].cur run data modify storage bs:__task_work cur set from storage bs:__task_work saved[0].cur
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run data modify storage bs:__task_work q set value []
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__task_work saved[0].q run data modify storage bs:__task_work q set from storage bs:__task_work saved[0].q
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run scoreboard players set #__bs_dir bs.__tasks 0
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__task_work saved[0].dir run execute store result score #__bs_dir bs.__tasks run data get storage bs:__task_work saved[0].dir
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run scoreboard players set #__bs_dyn_slot bs.__tasks 0
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape if data storage bs:__task_work saved[0].dyn run execute store result score #__bs_dyn_slot bs.__tasks run data get storage bs:__task_work saved[0].dyn
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 if data storage bs:__tasks current.result_shape if data storage bs:__tasks current.result_shape run data remove storage bs:__task_work saved[0]
execute if score #__bs_status bs.__tasks matches 2..3 if score #__bs_refs bs.__tasks matches ..0 run function say-some:__bs/task/remove_slot
data modify storage bs:__tasks current set value {}
