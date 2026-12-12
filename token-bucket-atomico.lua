-- KEYS[1]: chave do cliente (ex: rate_limit:cliente-1)
-- ARGV[1]: capacidade máxima (ex: 5.0)
-- ARGV[2]: taxa de recarga por segundo (ex: 0.5)
-- ARGV[3]: timestamp atual em segundos (com decimais)

local key = KEYS[1]
local capacity = tonumber(ARGV[1])
local refill_rate = tonumber(ARGV[2])
local now = tonumber(ARGV[3])

local bucket = redis.call("HMGET", key, "tokens", "last_refill")
local tokens = tonumber(bucket[1])
local last_refill = tonumber(bucket[2])

if not tokens then
    tokens = capacity
    last_refill = now
else
    local elapsed = math.max(0, now - last_refill)
    tokens = math.min(capacity, tokens + (elapsed * refill_rate))
    last_refill = now
end

local allowed = 0
if tokens >= 1.0 then
    tokens = tokens - 1.0
    allowed = 1
end

redis.call("HMSET", key, "tokens", tokens, "last_refill", last_refill)
-- Expira a chave automaticamente se o cliente ficar inativo (economiza RAM)
redis.call("EXPIRE", key, math.ceil(capacity / refill_rate) * 2)

return allowed