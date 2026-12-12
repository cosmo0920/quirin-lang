int acme_pool_get(void);
void acme_pool_put(void *item);
int acme_pool_get(void) { return 1; }
void acme_pool_put(void *item) { (void)item; }
