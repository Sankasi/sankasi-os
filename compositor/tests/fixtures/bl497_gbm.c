// Test-only GBM C ABI driver: explicit layout, real exported memfd and resource
// accounting. No DRM devices or session state are accessed.
#define _GNU_SOURCE
#include <stdint.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/mman.h>
#include <fcntl.h>
struct device { int fd; };
struct bo { struct device *device; uint32_t width, height; uint64_t modifier; int fd; };
static uint32_t live_devices, live_bos, plane_count=1;
uint32_t test_live_devices(void) { return live_devices; }
uint32_t test_live_bos(void) { return live_bos; }
void test_plane_count(uint32_t n) { plane_count=n; }
void *gbm_create_device(int fd) {
    if (fcntl(fd,F_GETFD)<0) return NULL;
    struct device *d=malloc(sizeof(*d));d->fd=fd;live_devices++;return d;
}
void gbm_device_destroy(void *dev) {live_devices--;free(dev);}
void *gbm_bo_create_with_modifiers2(void *dev,uint32_t w,uint32_t h,uint32_t format,
                                  const uint64_t *modifiers,uint32_t count,uint32_t flags) {
    if (!dev || count!=1 || flags!=6 || format!=0x34325258 || !w || !h) return NULL;
    if (fcntl(((struct device *)dev)->fd,F_GETFD)<0) return NULL;
    struct bo *b=calloc(1,sizeof(*b));b->device=dev;b->width=w;b->height=h;b->modifier=*modifiers;
    b->fd=memfd_create("BL497-owned-BO",MFD_CLOEXEC);
    if (b->fd<0 || ftruncate(b->fd,4096+(w*4+16)*h)) {free(b);return NULL;}
    live_bos++;return b;
}
void gbm_bo_destroy(void *obj) {struct bo *b=obj;close(b->fd);live_bos--;free(b);}
uint32_t gbm_bo_get_plane_count(void *obj) {(void)obj;return plane_count;}
uint32_t gbm_bo_get_stride(void *obj) {return ((struct bo *)obj)->width*4+16;}
uint32_t gbm_bo_get_offset(void *obj,int plane) {(void)obj;return plane==0?4096:0;}
uint32_t gbm_bo_get_format(void *obj) {(void)obj;return 0x34325258;}
union handle {void *ptr;uint32_t u32;uint64_t u64;};
union handle gbm_bo_get_handle(void *obj) {(void)obj;return (union handle){.u32=73};}
uint64_t gbm_bo_get_modifier(void *obj) {return ((struct bo *)obj)->modifier;}
int gbm_bo_get_fd(void *obj) {return fcntl(((struct bo *)obj)->fd,F_DUPFD_CLOEXEC,0);}
