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

    @Test void the_direct_worker_runs_on_the_caller() {
        IoWorker io = IoWorker.direct();
        String[] name = new String[1];
        assertTrue(io.submit(() -> name[0] = Thread.currentThread().getName()));
        assertEquals(Thread.currentThread().getName(), name[0]);
    }
}
