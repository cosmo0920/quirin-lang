void acme_pool_put(void *item);
void use_pool(void *item) { acme_pool_put(item); }
