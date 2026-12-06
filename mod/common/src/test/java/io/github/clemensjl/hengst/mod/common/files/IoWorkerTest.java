package io.github.clemensjl.hengst.mod.common.files;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.Test;

/** M8: the one file thread. Fixed queue, daemon, never blocks the caller, a failing task stops nothing. */
class IoWorkerTest {
    @Test void tasks_run_in_order_on_one_daemon_thread_named_hengst_io() throws Exception {
        IoWorker io = new IoWorker();
        List<String> seen = new CopyOnWriteArrayList<String>();
        CountDownLatch done = new CountDownLatch(3);
        for (int i = 0; i < 3; i++) {
            final int n = i;
            assertTrue(io.submit(() -> {
                seen.add(n + " " + Thread.currentThread().getName() + " " + Thread.currentThread().isDaemon());
                done.countDown();
            }));
        }
        assertTrue(done.await(5, TimeUnit.SECONDS));
        assertEquals("0 Hengst IO true", seen.get(0));
        assertEquals("2 Hengst IO true", seen.get(2));
        io.shutdown(1000);
    }

    @Test void a_full_queue_refuses_instead_of_blocking() throws Exception {
        IoWorker io = new IoWorker();
        CountDownLatch release = new CountDownLatch(1);
        CountDownLatch started = new CountDownLatch(1);
        assertTrue(io.submit(() -> {
            started.countDown();
            try {
                release.await(5, TimeUnit.SECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }));
        assertTrue(started.await(5, TimeUnit.SECONDS));
        int accepted = 0;
        for (int i = 0; i < IoWorker.QUEUE + 10; i++) {
            if (io.submit(() -> { })) accepted++;
        }
        assertEquals(IoWorker.QUEUE, accepted);
        release.countDown();
        io.shutdown(2000);
        assertFalse(io.submit(() -> { }), "nothing after the shutdown");
    }

    @Test void a_failing_task_does_not_stop_the_next() throws Exception {
        IoWorker io = new IoWorker();
        CountDownLatch ran = new CountDownLatch(1);
        io.submit(() -> { throw new IllegalStateException("boom"); });
        io.submit(ran::countDown);
        assertTrue(ran.await(5, TimeUnit.SECONDS));
        io.shutdown(1000);
    }

    /** Holds the file thread until {@code release} opens; returns once the blocker runs. */
    static void block(IoWorker io, CountDownLatch release) throws InterruptedException {
        CountDownLatch started = new CountDownLatch(1);
        assertTrue(io.submit(() -> {
            started.countDown();
            try {
                release.await(10, TimeUnit.SECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }));
        assertTrue(started.await(5, TimeUnit.SECONDS));
    }

    @Test void bulk_work_takes_only_a_small_part_of_the_queue() throws Exception {
        IoWorker io = new IoWorker();
        CountDownLatch release = new CountDownLatch(1);
        block(io, release);
        int bulk = 0;
        for (int i = 0; i < IoWorker.QUEUE; i++) {
            if (io.submitBulk(() -> { })) bulk++;
        }
        assertEquals(IoWorker.BULK, bulk);
        assertTrue(IoWorker.BULK <= IoWorker.QUEUE / 4, "a small part");
        int plain = 0;
        for (int i = 0; i < IoWorker.QUEUE + 10; i++) {
            if (io.submit(() -> { })) plain++;
        }
        assertEquals(IoWorker.QUEUE - IoWorker.BULK, plain, "saves and loads always find the rest");
        release.countDown();
        io.shutdown(2000);
    }

    @Test void dropped_bulk_work_never_runs_and_frees_its_places() throws Exception {
        IoWorker io = new IoWorker();
        CountDownLatch release = new CountDownLatch(1);
        block(io, release);
        java.util.concurrent.atomic.AtomicInteger ran = new java.util.concurrent.atomic.AtomicInteger();
        for (int i = 0; i < IoWorker.BULK; i++) assertTrue(io.submitBulk(ran::incrementAndGet));
        while (io.submit(() -> { })) { }
        io.dropBulk();
        for (int i = 0; i < IoWorker.BULK - 1; i++) assertTrue(io.submit(() -> { }), "a freed place");
        assertTrue(io.submitBulk(ran::incrementAndGet), "new bulk work is taken again");
        release.countDown();
        CountDownLatch drained = new CountDownLatch(1);
        while (!io.submit(drained::countDown)) Thread.sleep(5);
        assertTrue(drained.await(5, TimeUnit.SECONDS));
        assertEquals(1, ran.get(), "only the task queued after the drop ran");
        io.shutdown(1000);
    }

    @Test void stopping_drops_bulk_work_before_waiting_for_saves() throws Exception {
        IoWorker io = new IoWorker();
        CountDownLatch release = new CountDownLatch(1);
        block(io, release);
        java.util.concurrent.atomic.AtomicInteger decoded = new java.util.concurrent.atomic.AtomicInteger();
        for (int i = 0; i < IoWorker.BULK; i++) assertTrue(io.submitBulk(decoded::incrementAndGet));
        boolean[] saved = {false};
        assertTrue(io.submit(() -> saved[0] = true));
        new Thread(() -> {
            try {
                Thread.sleep(100);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            release.countDown();
        }).start();
        io.shutdown(5000);
        assertTrue(saved[0], "the save ran");
        assertEquals(0, decoded.get(), "no decoding after the stop");
    }

    @Test void the_direct_worker_runs_on_the_caller() {
        IoWorker io = IoWorker.direct();
        String[] name = new String[1];
        assertTrue(io.submit(() -> name[0] = Thread.currentThread().getName()));
        assertEquals(Thread.currentThread().getName(), name[0]);
        name[0] = null;
        assertTrue(io.submitBulk(() -> name[0] = Thread.currentThread().getName()));
        assertEquals(Thread.currentThread().getName(), name[0]);
    }
}
