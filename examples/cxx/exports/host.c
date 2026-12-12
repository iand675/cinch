#include "host-api.h"
int main(void) {
    if (cinch_export_host_api_add(20, 22) != 42) return 1;
    void* counter = cinch_export_host_api_Counter_new();
    if (cinch_export_host_api_Counter_add(counter, 41) != 42) return 2;
    cinch_export_host_api_Counter_delete(counter);
    return cinch_export_host_api_destroyed() == 42 ? 0 : 3;
}
