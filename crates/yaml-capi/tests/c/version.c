#include "common.h"

int main(void)
{
    int major = -1, minor = -1, patch = -1;
    char buf[32];
    yaml_get_version(&major, &minor, &patch);
    sprintf(buf, "%d.%d.%d", major, minor, patch);
    printf("string=%s numbers=%s equal=%d\n", yaml_get_version_string(), buf,
           strcmp(yaml_get_version_string(), buf) == 0);
    return 0;
}
